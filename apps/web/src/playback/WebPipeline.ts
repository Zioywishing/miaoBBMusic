import { deletePluginStorage } from '@/playback/storage'
import { PresentationClock } from '@/playback/PresentationClock'
import type { MediaStreamInfo, WebPlayerSnapshot, WebPlayerOpen, ProcessingNodeSelection, ProcessingGraphEdge } from '@contracts/player'
import workletUrl from '@/playback/pcm.worklet.js?url'

type VideoEntry = { frame: VideoFrame; id: number; timestamp: number; epoch: number }
const nodeTopology = (nodes: ProcessingNodeSelection[]) => JSON.stringify(nodes.map(({ parameters, ...node }) => node))
type HostCall = (method: string, payload?: Record<string, unknown>) => Promise<any>

// Minimal valid 42-byte fLaC STREAMINFO (48kHz, stereo, 16-bit, 4096 block) required by Chromium WebCodecs AudioDecoder.isConfigSupported.
export const FLAC_STREAMINFO_48K_STEREO = new Uint8Array([
  0x66, 0x4c, 0x61, 0x43, // "fLaC"
  0x80, 0x00, 0x00, 0x22, // last metadata block (STREAMINFO), length = 34
  0x10, 0x00, 0x10, 0x00, // min/max block size = 4096
  0x00, 0x00, 0x00, 0x00, 0x00, 0x00, // min/max frame size = 0
  0x0b, 0xb8, 0x02, 0xf0, 0x00, 0x00, 0x00, 0x00, // 48000 Hz, 2ch, 16-bit, 0 total samples
  0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
  0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, // 16-byte MD5 = 0
])

const HEVC_CODEC_RE = /^(?:hev1|hvc1)(?:\.|$)/i
const HEVC_DECODE_ERROR_RE = /VideoDecoder|hevc|hvc1|hev1|VIDEO_DECOD|Unsupported configuration|Codec is not supported/i

export const REFRESH_WINDOW_MS = 60_000
export const REFRESH_MAX_PER_WINDOW = 2
export const HEALTHY_PLAY_RESET_MS = 30_000

const NON_RECOVERABLE_ERROR_RE =
  /AUDIO_TRACK_MISSING|UNSUPPORTED_AUDIO_LAYOUT_CHANGE|HDR_DISPLAY_UNSUPPORTED|MEDIA_WORKER_FAILED|GRAPH_REVISION_CONFLICT|INVALID_|\b404\b/i

const RECOVERABLE_STREAM_ERROR_RE =
  /\b(?:403|410)\b|MEDIA_HTTP_STATUS:(?:403|410|502|503|504)\b|Failed to fetch|NetworkError|Load failed|ERR_NETWORK|ERR_INTERNET_DISCONNECTED|MEDIA_NETWORK/i

export function isRecoverableStreamError(error: string): boolean {
  const text = String(error ?? '')
  if (!text || NON_RECOVERABLE_ERROR_RE.test(text)) return false
  return RECOVERABLE_STREAM_ERROR_RE.test(text)
}

export interface WebPipelineOptions {
  now?: () => number
}

export interface WebPipelineStreamInfo extends MediaStreamInfo {
  offline?: boolean
  audioOnly?: boolean
}

export interface WebPipelineSnapshot extends WebPlayerSnapshot {
  offline?: boolean
  audioOnly?: boolean
  streamInfo?: WebPipelineStreamInfo | null
}

export class WebPipeline {
  private static readonly PLUGINS_LIST_CACHE_TTL_MS = 2_000
  readonly host: HostCall
  private readonly now: () => number
  private pluginsListInFlight: Promise<{ items: any[] }> | null = null
  private pluginsListCache: { items: any[]; expiresAt: number } | null = null
  private worker?: Worker; private sequence = 0; private pending = new Map<number, { resolve: (v: any) => void; reject: (e: Error) => void }>()
  private audio?: AudioContext; private output?: AudioWorkletNode; private video: VideoEntry[] = []; private canvas?: HTMLCanvasElement; private raf = 0
  private intentRevision = 0
  private requestedDesired: 'playing' | 'paused' = 'paused'
  private refreshingEpoch: number | undefined
  private refreshTimestamps: number[] = []
  private healthyPlaySinceMs: number | null = null
  private lastRecoverableFailure: { position: number; error: string } | null = null
  private onlineRecoveryAttempted = false
  private onlineRecoveryInFlight = false
  private flacSupport?: Promise<boolean>
  private flacFallbackTried = false
  private flacFallbackInFlight = false
  private hevcFallbackTried = false
  private hevcFallbackInFlight = false
  private openedRenderedFrames = 0
  private streamInfo: MediaStreamInfo | null = null
  private timeline = new PresentationClock()
  private outputState = 'paused'
  private docVisible = typeof document === 'undefined' ? true : !document.hidden
  private stageVisible = true
  private visible = typeof document === 'undefined' ? true : !document.hidden
  private videoCatchingUp = false
  private videoPendingResume = false
  private videoGeneration = 0
  private lastDeviceTime = 0
  private preferredTopology = ''; private resolvedGraph: unknown; private horizon = 0; private videoEnded = false; private source?: any; private analyser?: AnalyserNode; private opening?: WebPlayerOpen; private diagnostics = false; private control = Promise.resolve<unknown>(undefined)
  private clock = { position: 0, time: 0, playing: false }; private lastDrawn = -1; private submitted = 0
  private value: WebPlayerSnapshot = { epoch: 0, graphRevision: 0, graphState: 'ready', state: 'idle', desired: 'paused', positionMs: 0, durationMs: 0, volume: 1, rate: 1, renderedFrames: 0, droppedFrames: 0, audioFramesSubmitted: 0, bufferingCount: 0, reconnectCount: 0, backend: 'webcodecs-webaudio', nodes: [], edges: null }

  private readonly onVisibilityChange = () => {
    this.docVisible = !document.hidden
    this.applyVisibility(this.docVisible && this.stageVisible)
  }

  private readonly onOnline = () => {
    if (
      this.value.state === 'error'
      && this.lastRecoverableFailure
      && !this.onlineRecoveryAttempted
      && !this.onlineRecoveryInFlight
      && this.opening
    ) {
      this.onlineRecoveryAttempted = true
      this.onlineRecoveryInFlight = true
      const targetPosition = this.lastRecoverableFailure.position
      this.value.desired = 'playing'
      this.value.state = 'buffering'
      this.value.error = null
      this.value.waitReason = '正在重新连接'
      this.refreshTimestamps = []
      void this.recoverFromError(targetPosition).finally(() => {
        this.onlineRecoveryInFlight = false
      })
    }
  }

  constructor(transport: { request: unknown }, options: WebPipelineOptions = {}) {
    this.host = (method, payload = {}) => (transport.request as HostCall)(method, payload)
    this.now = options.now ?? (() => Date.now())
    if (typeof document !== 'undefined') {
      document.addEventListener('visibilitychange', this.onVisibilityChange)
    }
    if (typeof window !== 'undefined') {
      window.addEventListener('online', this.onOnline)
    }
  }

  dispose() {
    if (typeof document !== 'undefined') {
      document.removeEventListener('visibilitychange', this.onVisibilityChange)
    }
    if (typeof window !== 'undefined') {
      window.removeEventListener('online', this.onOnline)
    }
    this.clearVideo()
    if (this.worker) {
      this.worker.terminate()
      this.worker = undefined
    }
    for (const pending of this.pending.values()) {
      pending.reject(Error('PIPELINE_DISPOSED'))
    }
    this.pending.clear()
    this.source = undefined
    this.opening = undefined
    this.lastRecoverableFailure = null
    this.onlineRecoveryInFlight = false
    this.refreshingEpoch = undefined
    this.healthyPlaySinceMs = null
    this.invalidatePluginsListCache()
  }

  private resetRefreshBudget() {
    this.refreshTimestamps = []
    this.healthyPlaySinceMs = null
    this.lastRecoverableFailure = null
    this.onlineRecoveryAttempted = false
  }

  private consumeRefreshBudget(nowMs = this.now()): boolean {
    this.refreshTimestamps = this.refreshTimestamps.filter((ts) => nowMs - ts < REFRESH_WINDOW_MS)
    if (this.refreshTimestamps.length >= REFRESH_MAX_PER_WINDOW) return false
    this.refreshTimestamps.push(nowMs)
    return true
  }

  private applyRefreshedSource(refreshed: any) {
    if (!refreshed || (!refreshed.audioUrl && !refreshed.videoUrl)) {
      throw Error('MEDIA_SOURCE_EMPTY')
    }
    this.source = refreshed
    if (refreshed.contentIdentity !== undefined) {
      this.value.contentIdentity = refreshed.contentIdentity
    }
    if (Number.isFinite(refreshed.durationMs) && refreshed.durationMs > 0) {
      this.value.durationMs = refreshed.durationMs
    }
    if (refreshed.streamInfo !== undefined) {
      this.streamInfo = refreshed.streamInfo ?? this.streamInfo
      this.value.streamInfo = this.streamInfo
    }
    this.value.isPreview = Boolean(refreshed.isPreview)
  }

  private presentedContextTime() {
    if (!this.audio) return 0
    if (this.audio.state !== 'running') return this.lastDeviceTime
    const stamp = this.audio.getOutputTimestamp()
    const time = stamp.performanceTime && stamp.contextTime ? stamp.contextTime + Math.max(0, performance.now() - stamp.performanceTime) / 1000 : Math.max(0, this.audio.currentTime - this.audio.baseLatency - (this.audio.outputLatency ?? 0))
    return this.lastDeviceTime = Math.max(this.lastDeviceTime, Math.min(this.audio.currentTime, time))
  }

  snapshot() {
    const presented = this.timeline.sample(this.presentedContextTime())
    const recovering = this.refreshingEpoch !== undefined || this.onlineRecoveryInFlight || this.flacFallbackInFlight || this.hevcFallbackInFlight
    const state = recovering
      ? 'buffering'
      : ['idle', 'error', 'ended'].includes(this.value.state)
        ? this.value.state
        : this.value.desired === 'paused'
          ? 'paused'
          : presented.state === 'playing'
            ? 'playing'
            : presented.state === 'ended'
              ? 'ended'
              : 'buffering'
    if (state === 'ended' && this.value.state !== 'ended') { this.value.state = 'ended'; this.value.desired = 'paused'; this.clock.position = presented.position; this.sendControl(); void this.activate('player.changed') }
    const offline = this.isOffline
    const audioOnly = this.isAudioOnly
    const mergedStreamInfo: WebPipelineStreamInfo | null = this.streamInfo
      ? {
          ...this.streamInfo,
          videoWidth: audioOnly ? 0 : (this.value.videoWidth || this.streamInfo.videoWidth),
          videoHeight: audioOnly ? 0 : (this.value.videoHeight || this.streamInfo.videoHeight),
          ...(offline ? { offline: true } : {}),
          ...(audioOnly ? { audioOnly: true } : {}),
        }
      : offline || audioOnly
        ? {
            videoQuality: 0,
            videoCodec: '',
            videoCodecLabel: audioOnly ? '纯音频离线' : '',
            videoWidth: 0,
            videoHeight: 0,
            fps: null,
            videoBitrateKbps: 0,
            audioQuality: this.source?.selection?.audioQuality ?? 0,
            audioCodec: '',
            audioCodecLabel: '离线音频',
            audioBitrateKbps: 0,
            offline,
            audioOnly,
          }
        : null
    const v = {
      ...this.value,
      state,
      error: recovering ? null : (this.value.error ?? null),
      positionMs: this.position() * 1000,
      waitReason: state === 'buffering' ? (recovering ? '正在重新连接' : '正在缓冲') : null,
      streamInfo: mergedStreamInfo,
      offline,
      audioOnly,
      isPreview: this.isPreview,
    } as WebPipelineSnapshot
    if (this.diagnostics) v.diagnostics = { videoQueue: this.video.length, audioContext: this.audio?.state, currentTime: this.audio?.currentTime, outputTimestamp: this.audio?.getOutputTimestamp(), baseLatency: this.audio?.baseLatency, outputLatency: this.audio?.outputLatency, submittedFrames: this.submitted }
    return v
  }

  get isOffline(): boolean {
    return Boolean(this.source?.offline)
  }

  get isAudioOnly(): boolean {
    return Boolean(this.source?.audioOnly || (this.source && !this.source.videoUrl && this.source.audioUrl))
  }

  get isPreview(): boolean {
    return Boolean(this.source?.isPreview)
  }

  invalidatePluginsListCache() {
    this.pluginsListCache = null
    this.pluginsListInFlight = null
  }

  private async listPluginsCached(): Promise<{ items: any[] }> {
    const now = this.now()
    if (this.pluginsListCache && now < this.pluginsListCache.expiresAt) {
      return { items: [...this.pluginsListCache.items] }
    }
    if (this.pluginsListInFlight) {
      const res = await this.pluginsListInFlight
      return { items: [...res.items] }
    }
    const request = Promise.resolve(this.host('plugins.list')).then(
      (res) => {
        const items = Array.isArray(res?.items) ? [...res.items] : []
        if (this.pluginsListInFlight === request) {
          this.pluginsListInFlight = null
          this.pluginsListCache = { items, expiresAt: this.now() + WebPipeline.PLUGINS_LIST_CACHE_TTL_MS }
        }
        return { items }
      },
      (err) => {
        if (this.pluginsListInFlight === request) {
          this.pluginsListInFlight = null
        }
        throw err
      },
    )
    this.pluginsListInFlight = request
    const res = await request
    return { items: [...res.items] }
  }

  private effectiveHorizon() {
    return this.isAudioOnly || !this.visible || this.videoCatchingUp ? Infinity : this.horizon
  }

  private applyVisibility(nextVisible: boolean) {
    if (nextVisible === this.visible) return
    if (!nextVisible) {
      this.visible = false
      this.videoCatchingUp = false
      this.videoPendingResume = false
      this.videoGeneration++
      this.clearVideo()
      this.worker?.postMessage({ type: 'video-pause', epoch: this.value.epoch })
      this.sendControl()
      return
    }
    const position = this.position()
    this.visible = true
    this.videoGeneration++
    this.clearVideo()
    this.videoEnded = false
    if (this.source && this.value.state !== 'idle') {
      if (this.value.desired === 'paused') {
        this.videoCatchingUp = false
        this.videoPendingResume = true
        const frameFresh = this.lastDrawn >= 0 && Math.abs(this.lastDrawn - position) <= 0.15
        if (!frameFresh) {
          this.worker?.postMessage({
            type: 'video-resume',
            position,
            epoch: this.value.epoch,
            videoGeneration: this.videoGeneration,
            singleFrame: true,
          })
        }
        return
      }
      this.videoPendingResume = false
      this.videoCatchingUp = true
      this.sendControl()
      this.worker?.postMessage({ type: 'video-resume', position, epoch: this.value.epoch, videoGeneration: this.videoGeneration })
    } else {
      this.videoCatchingUp = false
      this.videoPendingResume = false
      this.worker?.postMessage({ type: 'video-resume', position, epoch: this.value.epoch, videoGeneration: this.videoGeneration })
    }
  }

  private position() {
    const position = this.value.desired === 'paused' || ['idle', 'error', 'ended'].includes(this.value.state) ? this.clock.position : this.timeline.sample(this.presentedContextTime()).position
    return Math.max(0, Math.min(this.value.durationMs / 1000 || Infinity, this.effectiveHorizon(), position))
  }

  private supportsFlacAudio(): Promise<boolean> {
    return (this.flacSupport ??= (async () => {
      if (typeof AudioDecoder === 'undefined' || typeof AudioDecoder.isConfigSupported !== 'function') return false
      try {
        const result = await AudioDecoder.isConfigSupported({
          codec: 'flac',
          sampleRate: 48000,
          numberOfChannels: 2,
          description: FLAC_STREAMINFO_48K_STEREO,
        })
        return Boolean(result?.supported)
      } catch {
        return false
      }
    })())
  }

  private async fallbackFromFlac(position: number, expectedEpoch?: number) {
    if (!this.opening || !this.source) return
    this.flacFallbackTried = true
    const previous = this.source
    const fallbackOpen: WebPlayerOpen = { ...this.opening, audioQuality: 30280, allowFlac: false }
    const fallbackSource = await this.host('media.resolve', fallbackOpen as unknown as Record<string, unknown>)
    if (expectedEpoch !== undefined && this.value.epoch !== expectedEpoch) {
      await this.host('media.release', { sourceId: fallbackSource.sourceId }).catch(() => {})
      return
    }
    this.opening = fallbackOpen
    this.source = fallbackSource
    this.value.contentIdentity = fallbackSource.contentIdentity
    this.value.durationMs = fallbackSource.durationMs
    this.value.isPreview = Boolean(fallbackSource.isPreview)
    const baseInfo: MediaStreamInfo = fallbackSource.streamInfo
      ? { ...fallbackSource.streamInfo }
      : {
          videoQuality: fallbackSource.selection?.videoQuality ?? previous.selection?.videoQuality ?? 0,
          videoCodec: this.streamInfo?.videoCodec ?? '',
          videoCodecLabel: this.streamInfo?.videoCodecLabel ?? '',
          videoWidth: this.value.videoWidth ?? this.streamInfo?.videoWidth ?? 0,
          videoHeight: this.value.videoHeight ?? this.streamInfo?.videoHeight ?? 0,
          fps: this.streamInfo?.fps ?? null,
          videoBitrateKbps: this.streamInfo?.videoBitrateKbps ?? 0,
          audioQuality: fallbackSource.selection?.audioQuality ?? 30280,
          audioCodec: 'mp4a.40.2',
          audioCodecLabel: 'AAC',
          audioBitrateKbps: 192,
        }
    this.streamInfo = { ...baseInfo, audioFallbackReason: 'flac-to-aac' }
    this.value.streamInfo = this.streamInfo
    await this.restart(position)
    if (previous?.sourceId) {
      await this.host('media.release', { sourceId: previous.sourceId }).catch(() => {})
    }
  }

  private async fallbackFromHevc(position: number, expectedEpoch?: number) {
    if (!this.opening || !this.source) return
    this.hevcFallbackTried = true
    const previous = this.source
    const fallbackOpen = { ...this.opening, allowHevc: false } as WebPlayerOpen & { allowHevc?: boolean }
    const fallbackSource = await this.host('media.resolve', fallbackOpen as unknown as Record<string, unknown>)
    if (expectedEpoch !== undefined && this.value.epoch !== expectedEpoch) {
      await this.host('media.release', { sourceId: fallbackSource.sourceId }).catch(() => {})
      return
    }
    this.opening = fallbackOpen
    this.source = fallbackSource
    this.value.contentIdentity = fallbackSource.contentIdentity
    this.value.durationMs = fallbackSource.durationMs
    this.value.isPreview = Boolean(fallbackSource.isPreview)
    this.streamInfo = fallbackSource.streamInfo ?? this.streamInfo
    this.value.streamInfo = this.streamInfo
    await this.restart(position)
    if (previous?.sourceId) {
      await this.host('media.release', { sourceId: previous.sourceId }).catch(() => {})
    }
  }

  private async initialize() {
    if (!this.worker) {
      this.worker = new Worker(new URL('./pipeline.worker.ts', import.meta.url), { type: 'module' })
      this.worker.onmessage = ({ data: d }) => {
        if (d.type === 'result') { const p = this.pending.get(d.id); this.pending.delete(d.id); d.error ? p?.reject(Error(d.error)) : p?.resolve(d.value); return }
        if (d.type === 'host') { const operation = d.method === 'plugins.call' && (d.payload.method.startsWith('player.') || ['plugin.exportBlob', 'plugin.exportStream'].includes(d.payload.method)) ? this.pluginCall(d.payload.id, d.payload.method, d.payload.payload) : this.host(d.method, d.payload); void operation.then(value => this.worker?.postMessage({ type: 'host-result', id: d.id, value }), error => this.worker?.postMessage({ type: 'host-result', id: d.id, error: String(error) })); return }
        if (d.type === 'plugin-event') { window.dispatchEvent(new CustomEvent('miaobb:plugin-event', { detail: d })); return }
        if (d.epoch !== this.value.epoch) { d.frame?.close(); return }
        if (d.type === 'failure') {
          if (this.refreshingEpoch === d.epoch || this.flacFallbackInFlight || this.hevcFallbackInFlight || this.onlineRecoveryInFlight) return
          const errText = String(d.error ?? '')
          if (
            this.source?.selection?.audioQuality === 30251
            && this.submitted === 0
            && this.opening
            && !this.flacFallbackTried
            && /UNSUPPORTED_AUDIO|flac|AudioDecoder|AUDIO_TRACK/i.test(errText)
          ) {
            this.flacFallbackTried = true
            this.flacFallbackInFlight = true
            const targetEpoch = d.epoch
            void this.fallbackFromFlac(this.position(), targetEpoch)
              .catch((error) => { if (this.value.epoch === targetEpoch) this.fail(String(error)) })
              .finally(() => { this.flacFallbackInFlight = false })
            return
          }
          if (
            HEVC_CODEC_RE.test(this.streamInfo?.videoCodec ?? '')
            && this.value.renderedFrames === this.openedRenderedFrames
            && this.opening
            && !this.hevcFallbackTried
            && HEVC_DECODE_ERROR_RE.test(errText)
          ) {
            this.hevcFallbackTried = true
            this.hevcFallbackInFlight = true
            const targetEpoch = d.epoch
            void this.fallbackFromHevc(this.position(), targetEpoch)
              .catch((error) => { if (this.value.epoch === targetEpoch) this.fail(String(error)) })
              .finally(() => { this.hevcFallbackInFlight = false })
            return
          }
          if (this.source && this.opening && isRecoverableStreamError(errText)) {
            if (this.consumeRefreshBudget()) {
              this.refreshingEpoch = d.epoch
              this.value.error = null
              this.value.state = 'buffering'
              this.value.waitReason = '正在重新连接'
              void this.refreshSource(d.epoch)
                .catch((error) => {
                  const msg = String(error)
                  if (isRecoverableStreamError(msg) || isRecoverableStreamError(errText)) {
                    this.lastRecoverableFailure = { position: this.position(), error: msg }
                  } else {
                    this.lastRecoverableFailure = null
                  }
                  if (this.value.epoch === d.epoch) this.fail(msg)
                })
                .finally(() => {
                  if (this.refreshingEpoch === d.epoch) this.refreshingEpoch = undefined
                })
            } else {
              this.lastRecoverableFailure = { position: this.position(), error: errText }
              this.fail(errText)
            }
          } else {
            this.lastRecoverableFailure = null
            this.fail(errText)
          }
          return
        }
        if (d.type === 'audio') { this.submitted += d.frames; this.value.audioFramesSubmitted += d.frames; this.output?.port.postMessage(d, [d.data.buffer]); return }
        if (d.type === 'video') {
          if (!this.visible || (d.videoGeneration !== undefined && d.videoGeneration !== this.videoGeneration)) { d.frame.close(); this.credit(d.id, d.epoch); return }
          const frameEnd = d.timestamp + (d.frame.duration ?? 33333) / 1e6
          this.video.push(d)
          if (this.videoCatchingUp) {
            const audioPos = this.position()
            if (frameEnd >= audioPos - 0.05) { this.videoCatchingUp = false; this.horizon = Math.max(frameEnd, audioPos); this.sendControl() }
          } else {
            this.horizon = Math.max(this.horizon, frameEnd); this.sendControl()
          }
          this.draw(); return
        }
        if (d.type === 'metadata') { this.value.durationMs = d.durationMs; return }
        if (d.type === 'audio-end') this.output?.port.postMessage({ type: 'end', epoch: d.epoch })
        if (d.type === 'video-end') { if (!this.visible || (d.videoGeneration !== undefined && d.videoGeneration !== this.videoGeneration)) return; this.videoCatchingUp = false; this.videoEnded = true; this.horizon = Infinity; this.sendControl() }
      }
      this.worker.onerror = event => { const error = Error(`MEDIA_WORKER_FAILED:${event.message ?? 'script load failed'}`); this.worker?.terminate(); this.worker = undefined; this.lastRecoverableFailure = null; this.refreshingEpoch = undefined; for (const pending of this.pending.values()) pending.reject(error); this.pending.clear(); this.fail(error.message) }
    }
  }

  private async initializeAudio() {
    await this.initialize()
    if (!this.audio) {
      this.audio = new AudioContext({ sampleRate: 48000, latencyHint: 'interactive' }); await this.audio.audioWorklet.addModule(workletUrl)
      this.output = new AudioWorkletNode(this.audio, 'miaobb-pcm', { outputChannelCount: [2] })
      this.output.connect(this.audio.destination)
      if (this.diagnostics && !this.analyser) { this.analyser = this.audio.createAnalyser(); this.output.connect(this.analyser) }
      this.output.port.onmessage = ({ data: d }) => {
        if (d.epoch !== this.value.epoch) return
        if (d.type === 'consumed') { this.credit(d.id, d.epoch); return }
        if (d.type === 'position') {
          if (d.state === 'buffering' && this.outputState !== 'buffering' && this.value.desired === 'playing') this.value.bufferingCount = (this.value.bufferingCount ?? 0) + 1
          this.outputState = d.state; this.timeline.update(d)
          if (d.state === 'playing' && this.value.desired === 'playing') {
            const currentNow = this.now()
            if (this.healthyPlaySinceMs === null) {
              this.healthyPlaySinceMs = currentNow
            } else if (currentNow - this.healthyPlaySinceMs >= HEALTHY_PLAY_RESET_MS) {
              this.refreshTimestamps = []
              this.onlineRecoveryAttempted = false
              this.lastRecoverableFailure = null
              this.healthyPlaySinceMs = currentNow
            }
          } else {
            this.healthyPlaySinceMs = null
          }
          // The device clock also presents due frames when the compositor delays animation callbacks.
          this.presentVideo(); this.draw()
        }
      }
    }
    await this.audio.resume()
  }

  private rpc(type: string, payload: Record<string, unknown> = {}): Promise<any> { const id = ++this.sequence; return new Promise((resolve, reject) => { this.pending.set(id, { resolve, reject }); this.worker!.postMessage({ type, id, ...payload }) }) }
  private credit(id: number, epoch: number) { this.worker?.postMessage({ type: 'credit', id, epoch }) }
  private sendControl() { this.output?.port.postMessage({ type: 'control', epoch: this.value.epoch, playing: this.value.desired === 'playing' && this.value.state !== 'error', volume: this.value.volume, rate: this.value.rate, horizon: this.effectiveHorizon() }) }
  private clearVideo() { cancelAnimationFrame(this.raf); this.raf = 0; for (const f of this.video) { f.frame.close(); this.credit(f.id, f.epoch) } this.video = [] }
  private fail(error: string) { this.healthyPlaySinceMs = null; this.clock.position = this.position(); this.clock.playing = false; this.value.error = error; this.value.state = 'error'; this.clearVideo(); this.sendControl(); if (this.worker) void this.rpc('stop').catch(() => {}) }
  attach(canvas: HTMLCanvasElement) { this.canvas = canvas; this.draw() }
  detach(canvas: HTMLCanvasElement) { if (this.canvas === canvas) this.canvas = undefined }

  async captureFramePng(): Promise<Blob | null> {
    if (!this.canvas || this.isAudioOnly) return null
    if (this.canvas.width <= 0 || this.canvas.height <= 0 || this.value.renderedFrames <= 0) return null
    if (typeof this.canvas.toBlob !== 'function') return null
    try {
      return await new Promise<Blob | null>((resolve) => {
        try {
          this.canvas!.toBlob((blob) => resolve(blob), 'image/png')
        } catch {
          resolve(null)
        }
      })
    } catch {
      return null
    }
  }

  private draw = () => {
    if (!this.canvas || !this.visible || !this.video.length && this.value.state !== 'playing') return
    if (this.raf) return
    this.raf = requestAnimationFrame(() => {
      this.raf = 0
      this.presentVideo()
      if (this.canvas && this.value.desired === 'playing' && this.video.length) this.draw()
    })
  }

  private presentVideo() {
    if (!this.canvas || !this.visible) return
    const position = this.position(); let selected: VideoEntry | undefined
    while (this.video[0] && this.video[0].timestamp <= position + .012) { if (selected) { selected.frame.close(); this.credit(selected.id, selected.epoch); this.value.droppedFrames++ } selected = this.video.shift() }
    if (!selected) return
    try {
      const f = selected.frame
      if (['pq', 'hlg', 'smpte2084', 'arib-std-b67'].includes(f.colorSpace.transfer ?? '')) throw Error('HDR_DISPLAY_UNSUPPORTED')
      if (this.canvas.width !== f.displayWidth || this.canvas.height !== f.displayHeight) { this.canvas.width = f.displayWidth; this.canvas.height = f.displayHeight }
      this.canvas.getContext('2d', { alpha: false })!.drawImage(f, 0, 0, this.canvas.width, this.canvas.height)
      this.value.videoWidth = f.displayWidth; this.value.videoHeight = f.displayHeight; this.value.renderedFrames++; this.lastDrawn = selected.timestamp
    } catch (error) { this.lastRecoverableFailure = null; this.fail(String(error)) }
    finally { selected.frame.close(); this.credit(selected.id, selected.epoch) }
  }

  request(method: string, payload: any = {}): Promise<any> {
    payload = JSON.parse(JSON.stringify(payload))
    if (['player.play', 'player.pause', 'player.stop'].includes(method)) { this.intentRevision++; this.requestedDesired = method === 'player.play' ? 'playing' : 'paused'; if (method !== 'player.play') { this.clock.position = this.position(); this.clock.playing = false; this.value.desired = 'paused'; this.sendControl() } }
    const intent = this.intentRevision; payload._intentRevision = intent
    if (method === 'player.snapshot') return Promise.resolve(this.snapshot())
    if (method === 'player.getGraph') return Promise.resolve({ nodes: this.value.nodes, edges: this.value.edges, graphRevision: this.value.graphRevision, source: this.opening ?? null, resolvedGraph: this.resolvedGraph }).then(value => structuredClone(value))
    if (method === 'player.metrics') { const waveform = this.analyser ? new Float32Array(this.analyser.fftSize) : undefined; if (waveform) this.analyser!.getFloatTimeDomainData(waveform); return Promise.resolve({ audioRms: waveform ? Math.sqrt(waveform.reduce((sum, v) => sum + v * v, 0) / waveform.length) : null, snapshot: this.snapshot(), runtime: 'web', tasks: {}, process: { available: false } }) }
    if (method === 'player.diagnostics') { this.diagnostics = payload.enabled; if (this.diagnostics && this.audio && this.output && !this.analyser) { this.analyser = this.audio.createAnalyser(); this.output.connect(this.analyser) } return Promise.resolve(this.snapshot()) }
    if (method === 'player.visibility') { this.stageVisible = payload?.visible !== false; this.applyVisibility(this.docVisible && this.stageVisible); return Promise.resolve(this.snapshot()) }
    if (['player.attachVideo', 'player.detachVideo', 'player.videoLayout'].includes(method)) return Promise.resolve({ attached: method !== 'player.detachVideo' })
    if (method === 'player.fullscreen') return this.host('window.fullscreen', payload)
    const run = this.control.then(() => ['player.play', 'player.pause'].includes(method) && intent !== this.intentRevision ? this.snapshot() : this.mutate(method, payload)).then(value => { if (['player.open', 'player.play', 'player.pause', 'player.stop'].includes(method)) void this.activate('player.changed'); return value }); this.control = run.catch(() => {}); return run
  }

  private async refreshSource(epoch: number) {
    const source = this.source, opening = this.opening!, position = this.position()
    this.clock = { position, time: this.audio?.currentTime ?? 0, playing: false }
    this.value.state = 'buffering'
    this.value.error = null
    this.value.waitReason = '正在重新连接'
    this.output?.port.postMessage({ type: 'control', epoch, playing: false, volume: this.value.volume, rate: this.value.rate, horizon: position })
    const refreshed = await this.host('media.resolve', { ...opening })
    if (!refreshed || (!refreshed.audioUrl && !refreshed.videoUrl)) {
      if (refreshed?.sourceId) await this.host('media.release', { sourceId: refreshed.sourceId }).catch(() => {})
      throw Error('MEDIA_SOURCE_EMPTY')
    }
    const run = this.control.then(async () => {
      if (this.value.epoch !== epoch) {
        if (refreshed.sourceId) await this.host('media.release', { sourceId: refreshed.sourceId }).catch(() => {})
        return
      }
      this.applyRefreshedSource(refreshed)
      await this.restart(position)
      this.value.reconnectCount = (this.value.reconnectCount ?? 0) + 1
      this.lastRecoverableFailure = null
      if (source?.sourceId) await this.host('media.release', { sourceId: source.sourceId }).catch(() => {})
    })
    this.control = run.catch(() => {})
    await run
  }

  private async recoverFromError(position: number) {
    const run = this.control.then(async () => {
      const opening = this.opening
      if (!opening || this.value.desired !== 'playing') return
      const previous = this.source
      try {
        await this.initializeAudio()
        const refreshed = await this.host('media.resolve', { ...opening })
        if (!this.opening || this.value.desired !== 'playing') {
          if (refreshed?.sourceId) await this.host('media.release', { sourceId: refreshed.sourceId }).catch(() => {})
          return
        }
        this.applyRefreshedSource(refreshed)
        await this.restart(position)
        this.value.reconnectCount = (this.value.reconnectCount ?? 0) + 1
        this.lastRecoverableFailure = null
        if (previous?.sourceId) await this.host('media.release', { sourceId: previous.sourceId }).catch(() => {})
      } catch (error) {
        const msg = String(error)
        if (isRecoverableStreamError(msg)) {
          this.lastRecoverableFailure = { position, error: msg }
        }
        this.fail(msg)
      }
    })
    this.control = run.catch(() => {})
    await run
  }

  private async restart(position: number) {
    this.clearVideo(); this.value.epoch++; this.videoGeneration++; this.videoCatchingUp = false; this.videoPendingResume = false; this.lastDrawn = -1; this.videoEnded = this.isAudioOnly; this.horizon = this.isAudioOnly ? Infinity : position; this.clock = { position, time: this.audio!.currentTime, playing: false }; this.value.positionMs = position * 1000; this.value.error = null; this.timeline.reset(position); this.outputState = 'paused'; this.healthyPlaySinceMs = null
    this.output!.port.postMessage({ type: 'reset', epoch: this.value.epoch, position }); this.value.state = this.value.desired === 'playing' ? 'buffering' : 'paused'
    try {
      try { await this.rpc('open', { epoch: this.value.epoch, source: this.source, position, visible: this.visible, videoGeneration: this.videoGeneration }) }
      catch (error) {
        const errText = String(error)
        if (!this.opening || !this.source || !isRecoverableStreamError(errText) || !this.consumeRefreshBudget()) throw error
        this.value.error = null
        this.value.state = 'buffering'
        this.value.waitReason = '正在重新连接'
        const previous = this.source
        const refreshed = await this.host('media.resolve', { ...this.opening })
        this.applyRefreshedSource(refreshed)
        await this.rpc('open', { epoch: this.value.epoch, source: this.source, position, visible: this.visible, videoGeneration: this.videoGeneration })
        this.value.reconnectCount = (this.value.reconnectCount ?? 0) + 1
        this.lastRecoverableFailure = null
        if (previous?.sourceId) await this.host('media.release', { sourceId: previous.sourceId }).catch(() => {})
      }
      this.sendControl(); this.draw()
    } catch (error) {
      const errText = String(error)
      if (isRecoverableStreamError(errText)) {
        this.lastRecoverableFailure = { position, error: errText }
      } else {
        this.lastRecoverableFailure = null
      }
      this.fail(errText)
      throw error
    }
  }

  private async mutate(method: string, p: any) {
    if (['player.open', 'player.seek', 'player.setNodes', 'player.setGraph'].includes(method)) this.resetRefreshBudget()
    if (method === 'player.open') {
      await this.initializeAudio()
      this.refreshingEpoch = undefined
      this.onlineRecoveryInFlight = false
      this.flacFallbackTried = false
      this.flacFallbackInFlight = false
      this.hevcFallbackTried = false
      this.hevcFallbackInFlight = false
      this.openedRenderedFrames = this.value.renderedFrames
      this.value.reconnectCount = 0
      this.value.error = null
      const allowFlac = p.allowFlac === false ? false : await this.supportsFlacAudio()
      const normalizedEpId = typeof p.epId === 'number' && Number.isFinite(p.epId) && p.epId > 0
        ? Math.trunc(p.epId)
        : undefined
      const resolvePayload: Record<string, unknown> = { ...p, allowFlac }
      if (normalizedEpId !== undefined) resolvePayload.epId = normalizedEpId
      else delete resolvePayload.epId
      const nodes: ProcessingNodeSelection[] = (p.nodes ?? this.value.nodes ?? []).map((n: ProcessingNodeSelection) => ({ ...n, instanceId: n.instanceId ?? crypto.randomUUID() }))
      const preference = nodeTopology(nodes); const prepared = await this.rpc('prepare', { nodes, edges: p.edges ?? null, source: resolvePayload }); this.preferredTopology = preference; this.resolvedGraph = prepared.resolvedGraph; nodes.splice(0, nodes.length, ...prepared.nodes)
      const source = await this.host('media.resolve', resolvePayload), previous = this.source
      const { _intentRevision, ...opened } = resolvePayload
      this.opening = opened as unknown as WebPlayerOpen
      this.source = source
      this.submitted = 0
      this.streamInfo = source.streamInfo ?? null
      this.value.streamInfo = this.streamInfo
      this.value.isPreview = Boolean(source.isPreview)
      this.value.contentIdentity = source.contentIdentity
      this.value.durationMs = source.durationMs
      if (this.isAudioOnly) { this.value.videoWidth = 0; this.value.videoHeight = 0 }
      this.value.nodes = nodes
      this.value.edges = p.edges ?? null
      this.value.graphRevision!++
      this.value.desired = p._intentRevision === this.intentRevision ? (p.autoplay === false ? 'paused' : 'playing') : this.requestedDesired
      const startSec = Math.max(0, Math.min((p.positionMs ?? 0) / 1000, source.durationMs / 1000))
      try {
        await this.restart(startSec)
      } catch (error) {
        if (
          this.source?.selection?.audioQuality === 30251
          && !this.flacFallbackTried
          && /UNSUPPORTED_AUDIO|flac|AudioDecoder|AUDIO_TRACK/i.test(String(error))
        ) {
          await this.fallbackFromFlac(startSec)
        } else if (
          HEVC_CODEC_RE.test(this.streamInfo?.videoCodec ?? '')
          && !this.hevcFallbackTried
          && HEVC_DECODE_ERROR_RE.test(String(error))
        ) {
          await this.fallbackFromHevc(startSec)
        } else {
          throw error
        }
      }
      if (previous) await this.host('media.release', { sourceId: previous.sourceId })
      return { ...this.snapshot(), selection: this.source.selection, contentIdentity: this.source.contentIdentity }
    }
    if (method === 'player.pause') { this.healthyPlaySinceMs = null; this.clock.position = this.position(); this.clock.time = this.audio?.currentTime ?? 0; this.clock.playing = false; this.value.desired = 'paused'; if (this.value.state !== 'idle' && this.value.state !== 'error') this.value.state = 'paused'; this.sendControl() }
    if (method === 'player.play') {
      if (this.value.state === 'error') {
        if (this.lastRecoverableFailure && this.opening) {
          const resumePos = this.clock.position
          const previous = this.source
          this.resetRefreshBudget()
          this.value.error = null
          this.value.desired = 'playing'
          this.value.state = 'buffering'
          this.value.waitReason = '正在重新连接'
          let refreshed: any
          try {
            await this.initializeAudio()
            refreshed = await this.host('media.resolve', { ...this.opening })
            this.applyRefreshedSource(refreshed)
            await this.restart(resumePos)
            this.value.reconnectCount = (this.value.reconnectCount ?? 0) + 1
            this.lastRecoverableFailure = null
            if (previous?.sourceId) await this.host('media.release', { sourceId: previous.sourceId }).catch(() => {})
            return this.snapshot()
          } catch (error) {
            if (refreshed?.sourceId && this.source?.sourceId !== refreshed.sourceId) {
              await this.host('media.release', { sourceId: refreshed.sourceId }).catch(() => {})
            } else if (previous?.sourceId && this.source?.sourceId !== previous.sourceId) {
              await this.host('media.release', { sourceId: previous.sourceId }).catch(() => {})
            }
            const msg = String(error)
            this.lastRecoverableFailure = isRecoverableStreamError(msg)
              ? { position: resumePos, error: msg }
              : null
            this.fail(msg)
            throw error
          }
        }
        throw Error(this.value.error ?? 'PLAYER_ERROR')
      }
      if (!this.source) throw Error('PLAYER_NOT_OPEN')
      await this.initializeAudio(); const ended = this.snapshot().state === 'ended'; this.value.desired = 'playing'; this.value.state = 'buffering'
      if (ended) { this.resetRefreshBudget(); await this.restart(0) }
      else if (this.videoPendingResume && this.visible) { this.videoPendingResume = false; this.videoCatchingUp = true; this.videoGeneration++; this.worker?.postMessage({ type: 'video-resume', position: this.position(), epoch: this.value.epoch, videoGeneration: this.videoGeneration }) }
      this.sendControl(); this.draw()
    }
    if (method === 'player.seek') { if (!Number.isFinite(p.positionMs)) throw Error('INVALID_POSITION'); if (this.source) await this.restart(Math.max(0, Math.min(p.positionMs / 1000, this.value.durationMs / 1000))) }
    if (method === 'player.volume') { if (!Number.isFinite(p.volume) || p.volume < 0 || p.volume > 1) throw Error('INVALID_VOLUME'); this.value.volume = p.volume; this.sendControl() }
    if (method === 'player.rate') { if (!Number.isFinite(p.rate) || p.rate < .5 || p.rate > 2) throw Error('INVALID_RATE'); this.clock.position = this.position(); this.clock.time = this.audio?.currentTime ?? 0; this.value.rate = p.rate; this.sendControl() }
    if (method === 'player.setNodes' || method === 'player.setGraph') {
      if (p.expectedRevision !== undefined && p.expectedRevision !== this.value.graphRevision) throw Error('GRAPH_REVISION_CONFLICT')
      await this.initialize(); const nodes = p.nodes.map((n: ProcessingNodeSelection) => ({ ...n, instanceId: n.instanceId ?? crypto.randomUUID() })), edges = p.edges ?? null
      const preference = nodeTopology(nodes)
      const same = (preference === nodeTopology(this.value.nodes ?? []) || preference === this.preferredTopology) && JSON.stringify(edges) === JSON.stringify(this.value.edges)
      if (same) { await this.rpc('parameters', { nodes }); const order = new Map((this.value.nodes ?? []).map((n, i) => [n.instanceId, i])); nodes.sort((a: ProcessingNodeSelection, b: ProcessingNodeSelection) => (order.get(a.instanceId) ?? 0) - (order.get(b.instanceId) ?? 0)) }
      else { const prepared = await this.rpc('prepare', { nodes, edges, source: this.opening }); this.resolvedGraph = prepared.resolvedGraph; nodes.splice(0, nodes.length, ...prepared.nodes); if (this.source) await this.restart(this.position()) }
      this.preferredTopology = preference; this.value.nodes = nodes; this.value.edges = edges; this.value.graphRevision!++; this.value.graphState = 'ready'
    }
    if (method === 'player.stop') { this.refreshingEpoch = undefined; this.onlineRecoveryInFlight = false; this.resetRefreshBudget(); this.value.reconnectCount = 0; this.value.error = null; this.clock.position = this.position(); this.clock.time = this.audio?.currentTime ?? 0; this.value.epoch++; this.timeline.reset(this.clock.position); this.output?.port.postMessage({ type: 'reset', epoch: this.value.epoch, position: this.clock.position }); this.videoPendingResume = false; this.videoCatchingUp = false; this.value.desired = 'paused'; this.value.state = 'idle'; this.clock.playing = false; this.sendControl(); this.clearVideo(); if (this.worker) await this.rpc('stop'); if (this.source) await this.host('media.release', { sourceId: this.source.sourceId }); this.source = undefined; this.opening = undefined; this.streamInfo = null; this.value.streamInfo = null; this.value.isPreview = false; this.flacFallbackTried = false; this.flacFallbackInFlight = false; this.hevcFallbackTried = false; this.hevcFallbackInFlight = false }
    if (method === 'player.reportOutputFailure') this.fail(p.error)
    return this.snapshot()
  }

  async activate(topic: string) {
    try {
      const { items } = await this.listPluginsCached()
      for (const item of items) {
        if (!item.enabled || !item.manifest.backgroundTasks?.some((task: { triggers: string[] }) => task.triggers.includes(topic))) continue
        await this.initialize(); await this.rpc('activate', { pluginId: item.manifest.id, topic })
      }
    } catch (error) { window.dispatchEvent(new CustomEvent('miaobb:plugin-activation-error', { detail: String(error) })) }
  }

  async pluginCall(id: string, method: string, payload: Record<string, unknown> = {}): Promise<any> {
    await this.host('plugins.requireEnabled', { id })
    if (method === 'plugin.exportBlob' || method === 'plugin.exportStream') {
      if (method === 'plugin.exportStream') await this.initialize(); const path = `exports/${crypto.randomUUID()}.dat`; let appended = false
      try {
        const stream = payload.stream as { method: string; request: Record<string, unknown>; chunks: number } | undefined
        const count = stream?.chunks ?? 1; if (!Number.isSafeInteger(count) || count < 1) throw Error('INVALID_EXPORT_STREAM')
        for (let index = 0; index < count; index++) {
          const result = stream ? await this.rpc('plugin-call', { pluginId: id, method: stream.method, payload: { ...stream.request, index } }) : payload
          const bytes = new Uint8Array(result.buffer as ArrayBuffer)
          for (let offset = 0; offset < bytes.length; offset += 192 * 1024) { const slice = bytes.subarray(offset, offset + 192 * 1024); let binary = ''; for (let i = 0; i < slice.length; i += 8192) binary += String.fromCharCode(...slice.subarray(i, i + 8192)); await this.host('plugins.call', { id, method: 'plugin.storage.writeBinary', payload: { path, area: 'temp', base64: btoa(binary), append: appended } }); appended = true }
        }
        return await this.host('plugins.call', { id, method: 'plugin.exportFile', payload: { path, area: 'temp', suggestedName: payload.filename ?? 'export.dat' } })
      } finally { await this.host('plugins.call', { id, method: 'plugin.storage.remove', payload: { path, area: 'temp' } }) }
    }
    payload = JSON.parse(JSON.stringify(payload))
    if (method.startsWith('player.')) return this.request(method, payload)
    const hostMethod = /^(?:app\.|accounts\.|auth\.|system\.|storage\.|media\.|search\.|video\.|favorite\.|settings\.|cache\.)/.test(method) || /^plugin\.(?:storage\.|download\.|network\.|events\.|exportFile$)/.test(method) || ['plugins.list', 'plugins.panel', 'plugins.checkUpdate'].includes(method)
    if (hostMethod) return this.host('plugins.call', { id, method, payload })
    await this.initialize(); return this.rpc('plugin-call', { pluginId: id, method, payload })
  }

  async mutatePlugin(method: string, payload: Record<string, unknown>) {
    if (method === 'plugins.setEnabled' && payload.enabled === true) {
      this.invalidatePluginsListCache()
      let result: any
      try {
        result = await this.host(method, payload)
      } finally {
        this.invalidatePluginsListCache()
      }
      void this.activate('startup')
      return result
    }
    const run = this.control.then(async () => {
      this.resetRefreshBudget()
      const position = this.position(), desired = this.value.desired, intent = this.intentRevision
      this.clearVideo(); this.value.epoch++; this.clock.position = position; this.timeline.reset(position); this.value.state = desired === 'playing' ? 'buffering' : this.value.state === 'idle' ? 'idle' : 'paused'; this.output?.port.postMessage({ type: 'reset', epoch: this.value.epoch, position })
      if (this.worker) await this.rpc('unload', { pluginId: payload.id })
      this.invalidatePluginsListCache()
      const result = await this.host(method, payload)
      this.invalidatePluginsListCache()
      if (method === 'plugins.uninstall' && payload.deleteData === true) await deletePluginStorage(String(payload.id))
      const nodes = this.value.nodes?.filter(n => n.pluginId !== payload.id || method === 'plugins.activatePending') ?? []
      if (this.worker) { const prepared = await this.rpc('prepare', { nodes, edges: null, source: this.opening }); this.resolvedGraph = prepared.resolvedGraph; nodes.splice(0, nodes.length, ...prepared.nodes) } this.value.nodes = nodes; this.value.edges = null; this.value.graphRevision!++
      this.value.desired = intent === this.intentRevision ? desired : this.requestedDesired; if (this.source) await this.restart(position)
      return result
    }); this.control = run.catch(() => {}); return run
  }
}
