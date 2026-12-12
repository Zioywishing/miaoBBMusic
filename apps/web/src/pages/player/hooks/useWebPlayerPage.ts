import { computed, onMounted, onUnmounted, ref, watch } from 'vue'
import type { NativeServices } from '@/services/NativeServices'
import type { WebPlayerSnapshot, ProcessingNodeSelection, ProcessingGraphEdge } from '@contracts/player'
import { usePlayerStore } from '@/stores/player'
import type { MobileMediaCommand } from '@/hybrid/MobileHost'

export function useWebPlayerPage(services: NativeServices) {
  const store = usePlayerStore()
  const snapshot = ref<WebPlayerSnapshot>()
  const volume = ref(1), rate = ref(1), message = ref(''), opening = ref(false), wanted = ref(store.playbackIntent)
  const selection = ref<{ videoQualities: number[]; audioQualities: number[]; audioQuality: number }>()
  const nodes = ref<ProcessingNodeSelection[]>([])
  const edges = ref<ProcessingGraphEdge[] | null>(null)
  let fullscreenQueue = Promise.resolve(), requestedNativeFullscreen = false
  function setFullscreen(enabled: boolean, restore = false) {
    // The player stage is independent of the Android application's system bars.
    store.expanded = enabled
    fullscreenQueue = fullscreenQueue.then(async () => {
      if (!mounted && !restore) return
      if (enabled) requestedNativeFullscreen = true
      await services.player.fullscreen(enabled, restore || !enabled)
      if (!enabled) requestedNativeFullscreen = false
    }).catch(() => { if (mounted) { store.expanded = false; message.value = '暂时无法切换全屏。' } })
    return fullscreenQueue
  }
  const systemMedia = 'mediaSession' in navigator ? navigator.mediaSession : undefined
  let systemAnchor: { position: number; rate: number; time: number; state: string; epoch: number } | undefined
  function publishSystemMedia(value: WebPlayerSnapshot) {
    if (!systemMedia) return
    const state = value.state === 'playing' ? 'playing' : 'paused'
    systemMedia.playbackState = state
    const now = performance.now(), position = value.positionMs / 1000
    const predicted = systemAnchor ? systemAnchor.position + (systemAnchor.state === 'playing' ? (now - systemAnchor.time) * systemAnchor.rate / 1000 : 0) : -1
    if (!systemAnchor || systemAnchor.epoch !== value.epoch || systemAnchor.state !== state || systemAnchor.rate !== value.rate || Math.abs(predicted - position) > .5) {
      if (value.durationMs > 0) systemMedia.setPositionState({ duration: value.durationMs / 1000, playbackRate: value.rate, position: Math.min(position, value.durationMs / 1000) })
      systemAnchor = { position, rate: value.rate, time: now, state, epoch: value.epoch }
    }
  }
  let pendingSeek = 0
  let mounted = false, generation = 0, operationRevision = 0, poll: ReturnType<typeof setTimeout> | undefined
  function accept(value: WebPlayerSnapshot) {
    const recovered=!!snapshot.value?.error&&!value.error
    snapshot.value = value; publishSystemMedia(value)
    volume.value = value.volume; rate.value = value.rate
    if (value.nodes) nodes.value = value.nodes
    if (value.edges !== undefined) edges.value = value.edges
    const session = store.session
    if (session) { session.positionMs = value.positionMs; session.durationMs = value.durationMs || session.durationMs; session.playing = value.state === 'playing' }
    if (!opening.value) { wanted.value = value.desired === 'playing'; store.playbackIntent = wanted.value }
    if (value.error) message.value = userMessage(value.error)
    else if(recovered) message.value=''
  }
  function userMessage(error:unknown){const code=error instanceof Error?error.message:String(error);return code.includes('PLUGIN_ORDER_CONFLICT')?'插件的处理顺序存在冲突，请调整后重试。':code.includes('GRAPH_')||code.includes('PLUGIN_PLAN_')?'这些播放效果暂时无法组合，请调整后重试。':'暂时无法播放，请重试。'}
  async function report(error: unknown) {
    const initial=userMessage(error);message.value=initial
    const conflict=String(error instanceof Error?error.message:error).match(/PLUGIN_ORDER_CONFLICT:([a-zA-Z0-9._,-]+)/)?.[1]
    if(!conflict)return
    try{const{items}=await services.plugins.list(),ids=new Set(conflict.split(',')),names=items.filter(p=>ids.has(p.manifest.id)).map(p=>`「${p.manifest.name}」`);if(names.length&&message.value===initial)message.value=`${names.join('与')}的顺序要求存在冲突，当前播放未更改。`}catch{}
  }
  async function observe(current: number) {
    if (!mounted || current !== generation) return
    const revision = operationRevision
    try { const value = await services.player.snapshot(); if (mounted && current === generation && revision === operationRevision && !opening.value) accept(value) } catch (error) { if (current === generation) report(error) }
    if (mounted && current === generation) poll = setTimeout(() => void observe(current), wanted.value || opening.value ? 100 : 500)
  }
  async function bind(positionMs = store.session?.positionMs ?? 0, quality = store.session?.quality ?? 80, audioQuality = selection.value?.audioQuality) {
    const session = store.session
    if (!session) return
    const current = ++generation
    pendingSeek = positionMs
    clearTimeout(poll); opening.value = true; wanted.value = store.playbackIntent; message.value = ''; snapshot.value = undefined
    try {
      await services.player.attachVideo()
      if (!mounted || current !== generation) return
      await services.player.pause()
      if (!mounted || current !== generation) return
      const result = await services.player.open({ videoId: session.videoId, partId: session.partId, quality, audioQuality, positionMs, autoplay: false, nodes: nodes.value, edges: edges.value })
      if (!mounted || current !== generation) return
      if (result.selection) selection.value = result.selection
      accept(result)
      let acknowledged = result
      let appliedPosition = positionMs
      while (mounted && current === generation && pendingSeek !== appliedPosition) {
        appliedPosition = pendingSeek
        acknowledged = await services.player.seek(appliedPosition)
        accept(acknowledged)
      }
      while (mounted && current === generation && acknowledged.desired !== (wanted.value ? 'playing' : 'paused')) {
        acknowledged = await (wanted.value ? services.player.play() : services.player.pause())
        accept(acknowledged)
      }
      if (current !== generation) return
      opening.value = false
      void observe(current)
    } catch (error) { if (current === generation) { opening.value = false; report(error) } }
  }
  async function action(operation: () => Promise<WebPlayerSnapshot>) {
    message.value = ''
    const current = generation
    const revision = ++operationRevision
    try { const result = await operation(); if (mounted && current === generation && revision === operationRevision) accept(result); return true } catch (error) { if (current === generation) await report(error); return false }
  }
  const actions = {
    togglePlayback() {
      wanted.value = !wanted.value; store.playbackIntent = wanted.value
      if (!opening.value) { if (wanted.value && snapshot.value?.state === 'idle') void bind(0); else void action(() => wanted.value ? services.player.play() : services.player.pause()) }
    },
    seek(positionMs: number) {
      const target = Math.max(0, Math.min(positionMs, store.session?.durationMs ?? positionMs))
      if (opening.value) { pendingSeek = target; if (store.session) store.session.positionMs = target; return Promise.resolve() }
      return action(() => services.player.seek(target))
    },
    retryPlayback() { store.playbackIntent = true; return bind() },
    changeQuality(value: number) { if (store.session) store.session.quality = value; return bind(store.session?.positionMs ?? 0, value) },
    changeAudioQuality(value: number) { return bind(store.session?.positionMs ?? 0, store.session?.quality ?? 80, value) },
    setVolume(value: number) { volume.value = Math.max(0, Math.min(1, value)); return action(() => services.player.volume(volume.value)) },
    cyclePlaybackRate() { const rates = [1, 1.25, 1.5, 2]; rate.value = rates[(rates.indexOf(rate.value) + 1) % rates.length]!; return action(() => services.player.rate(rate.value)) },
    async setNodes(value: ProcessingNodeSelection[]) { if (!await action(() => services.player.setNodes(value, snapshot.value?.graphRevision))) throw new Error(message.value) },
    async setGraph(value: ProcessingNodeSelection[], connections: ProcessingGraphEdge[], revision?: number) { if (await action(() => services.player.setGraph(value, connections, revision ?? snapshot.value?.graphRevision))) { nodes.value = value; edges.value = connections } else throw new Error(message.value) },
    fullscreen() { return setFullscreen(!store.expanded) },
    exitFullscreen() { return setFullscreen(false, true) },
    setPlaybackRate(value: number) { rate.value = value; return action(() => services.player.rate(value)) },
    report,
  }
  function mediaCommand(command: MobileMediaCommand, positionMs?: number) {
    if (command === 'seek' && positionMs !== undefined) void actions.seek(positionMs)
    else if (command === 'play' && !wanted.value || (command === 'pause' || command === 'stop') && wanted.value) actions.togglePlayback()
  }
  onMounted(() => {
    mounted = true; window.__miaoMobileMediaCommand = mediaCommand
    store.attached = !!store.session
    if (systemMedia) {
      systemMedia.metadata = new MediaMetadata({ title: store.session?.title ?? '', artist: store.session?.authorName ?? '' })
      systemMedia.setActionHandler('play', () => { if (snapshot.value?.state === 'idle') { store.playbackIntent = true; void bind(0) } else void action(() => services.player.play()) })
      systemMedia.setActionHandler('pause', () => { void action(() => services.player.pause()) })
      systemMedia.setActionHandler('stop', () => { void action(() => services.player.stop()) })
      systemMedia.setActionHandler('seekto', event => { if (event.seekTime !== undefined) void actions.seek(event.seekTime * 1000) })
      systemMedia.setActionHandler('seekbackward', event => { void actions.seek((snapshot.value?.positionMs ?? 0) - (event.seekOffset ?? 10) * 1000) })
      systemMedia.setActionHandler('seekforward', event => { void actions.seek((snapshot.value?.positionMs ?? 0) + (event.seekOffset ?? 10) * 1000) })
    }
    void services.player.graph().then(value => { nodes.value = value.nodes; edges.value = value.edges ?? null }).then(() => bind()).catch(report)
  })
  watch(() => store.session?.sessionId, () => { if (mounted) void bind() })
  onUnmounted(() => {
    mounted = false; generation++; clearTimeout(poll)
    if (systemMedia) { for (const action of ['play', 'pause', 'stop', 'seekto', 'seekbackward', 'seekforward'] as MediaSessionAction[]) systemMedia.setActionHandler(action, null); systemMedia.playbackState = 'none'; systemMedia.metadata = null }
    store.attached = false
    store.expanded = false
    if (requestedNativeFullscreen) void setFullscreen(false, true)
    if (window.__miaoMobileMediaCommand === mediaCommand) delete window.__miaoMobileMediaCommand
    void services.player.stop().finally(() => services.player.detachVideo()).catch(() => {})
  })
  return { actions, vm: computed(() => ({
    session: store.session ? { ...store.session, positionLabel: duration(store.session.positionMs), durationLabel: duration(store.session.durationMs), qualityLabel: videoQuality(store.session.quality), nextQuality: 80 } : null,
    epoch: snapshot.value?.epoch ?? 0, outputGeneration: snapshot.value?.outputGeneration ?? 0, videoWidth: snapshot.value?.videoWidth, videoHeight: snapshot.value?.videoHeight,
    videoQualities: (selection.value?.videoQualities ?? []).map(value => ({ value, label: videoQuality(value) })).reverse(),
    audioQualities: (selection.value?.audioQualities ?? []).map(value => ({ value, label: audioQuality(value) })).reverse(), audioQuality: selection.value?.audioQuality ?? 0,
    fullscreen: store.expanded, qualityPending: opening.value, playbackBuffering: opening.value || ['preparing', 'seeking', 'buffering'].includes(snapshot.value?.state ?? ''),
    waitReason: snapshot.value?.waitReason ?? undefined, playbackError: message.value, playbackFailed: snapshot.value?.state === 'error', desiredPlaying: wanted.value,
    volume: volume.value, volumeLabel: `${Math.round(volume.value * 100)}%`, playbackRateLabel: `${rate.value}×`, nodes: nodes.value, edges: edges.value, graphRevision: snapshot.value?.graphRevision ?? 0,
  })) }
}
function duration(ms: number) { return `${Math.floor(ms / 60000)}:${String(Math.floor(ms % 60000 / 1000)).padStart(2, '0')}` }
function videoQuality(value: number) { return ({ 6: '240P', 16: '360P', 32: '480P', 64: '720P', 74: '720P 60帧', 80: '1080P', 112: '1080P 高码率', 116: '1080P 60帧', 120: '4K', 125: 'HDR', 126: '杜比视界', 127: '8K' } as Record<number, string>)[value] ?? `画质 ${value}` }
function audioQuality(value: number) { return ({ 30216: '标准 · AAC', 30232: '较高 · AAC', 30280: '高品质 · AAC' } as Record<number, string>)[value] ?? `音轨 ${value}` }
