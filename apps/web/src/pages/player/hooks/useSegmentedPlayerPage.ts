import { computed, nextTick, onMounted, onUnmounted, ref, watch } from 'vue'
import type { NativeServices } from '@/services/NativeServices'
import type { AudioMode } from '@/types/app'
import type { SeparationTaskSnapshot } from '@contracts/generated/miaobb/v2/playback'
import { ResourcePlaybackController } from '@/playback/ResourcePlaybackController'
import { usePlayerStore } from '@/stores/player'

/** Page composition only: resource playback and task submission have independent lifetimes. */
export function useSegmentedPlayerPage(services: NativeServices) {
  const store = usePlayerStore()
  const volume = ref(1), playbackRate = ref(1), playbackBuffering = ref(false), playbackError = ref('')
  const desiredPlaying = ref(false)
  const playbackFailed = ref(false)
  let opening = false, wanted = true, intentRevision = 0
  const separationStatus = ref<'idle' | 'preparing' | 'streaming' | 'ready' | 'error'>('idle')
  const task = ref<SeparationTaskSnapshot>()
  let controller: ResourcePlaybackController | undefined
  let media: HTMLVideoElement | undefined
  let sourceGeneration = 0, taskGeneration = 0, qualityIntent = 0, openIntent = 0
  let timer: ReturnType<typeof setTimeout> | undefined
  let requestId: string | undefined
  const wantsInstrumental = ref(false)
  let audioIntent = 0
  let mounted = false

  function report(error: unknown) {
    const code = errorCode(error)
    playbackError.value = code === 'MODEL_NOT_INSTALLED' ? '请先在模型页面安装并启用人声分离模型。' : '播放或音频处理遇到问题，请重试。'
  }
  async function detachRequest() {
    const previous = requestId
    requestId = undefined
    if (previous) await services.playback.releaseRequest(previous).catch(() => undefined)
  }
  async function bind() {
    const resumePositionMs = store.session?.positionMs ?? 0
    openIntent++
    const generation = ++sourceGeneration
    opening = true; wanted = true; desiredPlaying.value = true; playbackBuffering.value = true
    playbackFailed.value = false
    taskGeneration++
    clearTimeout(timer)
    void detachRequest()
    wantsInstrumental.value = false; task.value = undefined; separationStatus.value = 'idle'
    const old = controller
    controller = undefined
    await old?.dispose()
    await nextTick()
    const session = store.session
    const element = document.querySelector<HTMLVideoElement>('[data-player-media]') ?? undefined
    if (!mounted || generation !== sourceGeneration || !session || !element) return
    media = element
    // A newly resolved resource contains original audio. A retained page session
    // must never label that output as accompaniment from an earlier controller.
    session.audioMode = 'original'
    playbackError.value = ''
    const player = new ResourcePlaybackController(media, observation => {
      if (generation !== sourceGeneration || store.session?.sessionId !== session.sessionId) return
      store.session.positionMs = Math.round(observation.position * 1000)
      store.session.playing = observation.state === 'playing'
      desiredPlaying.value = opening ? wanted : observation.desired === 'playing'
      playbackBuffering.value = ['loading', 'buffering'].includes(observation.state)
      if (observation.error) { playbackError.value = observation.error; playbackFailed.value = true }
    })
    controller = player
    try {
      const resource = await services.playback.resolve(session.videoId, session.partId, session.quality)
      if (!mounted || generation !== sourceGeneration) { await resource.release(); return }
      const snapshot = await resource.get()
      if (!mounted || generation !== sourceGeneration) { await resource.release(); return }
      session.durationMs = snapshot.timeline!.durationMicros / 1000
      await player.load(resource, Math.min(resumePositionMs / 1000, Math.max(0, session.durationMs / 1000 - .1)))
      if (generation === sourceGeneration) {
        opening = false
        if (wanted && player.snapshot().state !== 'error') player.play()
        else player.pause()
      }
    } catch (error) { if (generation === sourceGeneration) { opening = false; desiredPlaying.value = false; playbackBuffering.value = false; playbackFailed.value = true; report(error) } }
  }
  async function poll(generation: number) {
    const current = task.value
    if (!current || generation !== taskGeneration || !mounted) return
    try {
      const updated = await services.playback.task(current.taskId)
      if (generation !== taskGeneration || !mounted) return
      task.value = updated
      if (['failed', 'cancelled', 'paused'].includes(updated.state)) {
        separationStatus.value = updated.state === 'failed' ? 'error' : 'idle'
        if (updated.error === 'DISK_BUDGET_EXHAUSTED') playbackError.value = '分离任务已暂停：磁盘预算不足。清理任务缓存或调整预算后，可重新选择伴奏继续。'
        wantsInstrumental.value = false
        return
      }
      separationStatus.value = updated.state === 'completed' ? 'ready' : 'preparing'
      if (wantsInstrumental.value && updated.artifactKey && updated.generation > 0 && controller) {
        try {
          const intent = audioIntent
          const artifact = await services.playback.artifact(updated.artifactKey)
          if (generation !== taskGeneration || !mounted || intent !== audioIntent || !wantsInstrumental.value) { await artifact.release(); return }
          await controller.switchAudio(artifact)
          if (generation !== taskGeneration || !mounted || intent !== audioIntent) return
          if (store.session) store.session.audioMode = 'instrumental'
          separationStatus.value = updated.state === 'completed' ? 'ready' : 'streaming'
          wantsInstrumental.value = false
        } catch (error) {
          if (!wantsInstrumental.value) return
          // A producer may not yet cover the current target; the old track keeps playing.
          // A seek can supersede only the consumer switch; retry its new target
          // without changing the independent producer's status or ownership.
          if (!(error instanceof DOMException && error.name === 'AbortError') &&
              (updated.state === 'completed' || !['AUDIO_TARGET_NOT_READY', 'ARTIFACT_NOT_READY'].includes(errorCode(error)))) throw error
        }
      } else if (store.session?.audioMode === 'instrumental' && updated.state !== 'completed') separationStatus.value = 'streaming'
      if (updated.state === 'completed' && !wantsInstrumental.value) return
    } catch (error) {
      if (generation !== taskGeneration || !mounted) return
      wantsInstrumental.value = false; separationStatus.value = 'error'; report(error); return
    }
    if (generation === taskGeneration && mounted) timer = setTimeout(() => void poll(generation), 500)
  }
  const actions = {
    async retryPlayback() {
      if (opening || !mounted || !store.session) return
      await bind()
    },
    async open(videoId: string, partId: string) {
      const intent = ++openIntent
      const session = await services.playback.create({ videoId, partId })
      if (mounted && intent === openIntent) store.replace(session)
    },
    togglePlayback() {
      intentRevision++
      if (opening) { wanted = !wanted; desiredPlaying.value = wanted; if (!wanted) controller?.pause(); return }
      if (playbackFailed.value) { void actions.retryPlayback(); return }
      if (!controller) return
      try { if (controller.snapshot().desired === 'playing') controller.pause(); else controller.play() } catch (error) { report(error) }
    },
    async seek(positionMs: number) { const generation = sourceGeneration; try { playbackError.value = ''; await controller?.seek(positionMs / 1000) } catch (error) { if (generation === sourceGeneration) report(error) } },
    async changeQuality(quality: number) {
      const session = store.session, player = controller, generation = sourceGeneration, change = ++qualityIntent
      if (!session || !player) return
      try {
        const resource = await services.playback.resolve(session.videoId, session.partId, quality)
        if (generation !== sourceGeneration || change !== qualityIntent) { await resource.release(); return }
        const resume = player.snapshot().desired === 'playing', intent = intentRevision
        await player.switchResource(resource)
        if (generation !== sourceGeneration || change !== qualityIntent) return
        session.quality = quality; session.audioMode = 'original'
        if (resume && intent === intentRevision && player.snapshot().state !== 'error') player.play()
      } catch (error) { if (generation === sourceGeneration) report(error) }
    },
    async setAudioMode(mode: AudioMode) {
      if (mode !== 'original') return actions.enableInstrumental()
      audioIntent++
      wantsInstrumental.value = false
      const generation = sourceGeneration, session = store.session
      try { await controller?.switchAudio(); if (generation === sourceGeneration && session) session.audioMode = 'original' } catch (error) { if (generation === sourceGeneration) report(error) }
    },
    async enableInstrumental() {
      const session = store.session
      if (!session || !controller || wantsInstrumental.value || session.audioMode === 'instrumental') return
      audioIntent++
      playbackError.value = ''; wantsInstrumental.value = true; separationStatus.value = 'preparing'
      const generation = ++taskGeneration
      clearTimeout(timer)
      try {
        const config = await services.playback.configuration()
        if (generation !== taskGeneration || !mounted) return
        await detachRequest()
        const id = crypto.randomUUID()
        const result = await services.playback.ensure({ source: { provider: 'bilibili', videoId: session.videoId, partId: session.partId, sourceVersion: '' },
          modelHash: config.modelHash, processingVersion: config.processingVersion, requestId: id, priority: 80 })
        if (generation !== taskGeneration || !mounted) { await services.playback.releaseRequest(id); return }
        requestId = id; task.value = result
        if (['paused', 'cancelled', 'failed'].includes(result.state)) {
          const resumed = await services.playback.command('resume', { taskId: result.taskId, expectedRevision: result.revision, requestId: crypto.randomUUID() })
          if (generation !== taskGeneration || !mounted) return
          task.value = resumed
        }
        void poll(generation)
      } catch (error) { if (generation === taskGeneration) { wantsInstrumental.value = false; separationStatus.value = 'error'; report(error) } }
    },
    async cancelCurrentSeparation() {
      const current = task.value
      if (!current) return
      wantsInstrumental.value = false
      const generation = taskGeneration
      try {
        let latest = current
        let result: SeparationTaskSnapshot
        try { result = await services.playback.command('cancel', { taskId: latest.taskId, expectedRevision: latest.revision, requestId: crypto.randomUUID() }) }
        catch (error) {
          if (errorCode(error) !== 'TASK_CONFLICT') throw error
          latest = await services.playback.task(current.taskId)
          result = await services.playback.command('cancel', { taskId: latest.taskId, expectedRevision: latest.revision, requestId: crypto.randomUUID() })
        }
        if (generation !== taskGeneration || !mounted) return
        task.value = result
        await actions.setAudioMode('original')
        if (generation === taskGeneration) separationStatus.value = 'idle'
      } catch (error) { if (generation === taskGeneration) report(error) }
    },
    captureMediaTime() {
      // load() dispatches timeupdate at zero for the detached source. Only the
      // controller knows whether currentTime belongs to the selected generation.
      if (!opening && store.session && controller) store.session.positionMs = Math.round(controller.snapshot().position * 1000)
    },
    mediaEnded() { if (store.session) store.session.playing = false },
    syncMedia() { if (media) { media.volume = volume.value; media.playbackRate = playbackRate.value } },
    setVolume(value: number) { volume.value = Math.max(0, Math.min(1, value)); actions.syncMedia() },
    cyclePlaybackRate() { const rates = [1, 1.25, 1.5, 2]; playbackRate.value = rates[(rates.indexOf(playbackRate.value) + 1) % rates.length]!; actions.syncMedia() },
    async fullscreen() { try { await media?.requestFullscreen() } catch (error) { report(error) } },
  }
  onMounted(() => { mounted = true; void bind() })
  watch(() => store.session?.sessionId, () => { if (mounted) void bind() })
  onUnmounted(() => { mounted = false; openIntent++; sourceGeneration++; taskGeneration++; clearTimeout(timer); void detachRequest(); void controller?.dispose() })
  return { actions, vm: computed(() => ({
    session: store.session ? { ...store.session, positionLabel: duration(store.session.positionMs), durationLabel: duration(store.session.durationMs), qualityLabel: store.session.quality >= 80 ? '1080P' : '720P', nextQuality: store.session.quality === 80 ? 64 : 80 } : null,
    separationStatus: separationStatus.value,
    instrumentalPending: wantsInstrumental.value,
    separationTitle: separationStatus.value === 'ready' ? '伴奏已准备好' : separationStatus.value === 'streaming' ? '正在播放伴奏' : separationStatus.value === 'preparing' ? '正在准备伴奏' : separationStatus.value === 'error' ? '伴奏处理失败' : '本地人声分离',
    separationDescription: separationStatus.value === 'preparing' ? (wantsInstrumental.value ? '原声可继续播放，目标位置的伴奏就绪后切换' : '分离任务在后台继续，可随时选择伴奏') : separationStatus.value === 'streaming' ? '后续伴奏在后台继续生成' : separationStatus.value === 'error' ? '可检查模型后重试' : '分离任务独立运行，关闭播放页面不会取消任务',
    separationProgressStyle: separationStatus.value === 'ready' ? '100%' : '0%',
    playbackFailed: playbackFailed.value, desiredPlaying: desiredPlaying.value, playbackBuffering: playbackBuffering.value, playbackError: playbackError.value,
    volume: volume.value, volumeLabel: `${Math.round(volume.value * 100)}%`, playbackRateLabel: `${playbackRate.value}×`,
  })) }
}
function duration(ms: number) { return `${Math.floor(ms / 60000)}:${String(Math.floor(ms % 60000 / 1000)).padStart(2, '0')}` }

function errorCode(error: unknown): string { return error && typeof error === 'object' && 'code' in error ? String(error.code) : error instanceof Error ? error.message : 'UNKNOWN' }
