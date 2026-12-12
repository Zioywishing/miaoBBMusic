import { computed, onMounted, onUnmounted, ref, watch, watchEffect } from 'vue'
import { normalizeAudioEffects } from '@/playback/AudioEffectsChain'
import type { NativeServices } from '@/services/NativeServices'
import type {
  AudioEffectsConfig,
  ProcessingGraphEdge,
  ProcessingNodeSelection,
  WebPlayerSnapshot,
} from '@contracts/player'
import type { MobileMediaCommand } from '@/hybrid/MobileHost'
import type { AutoNextTarget } from '@/pages/player/types'
import { useHistoryStore } from '@/stores/history'
import { usePlayerStore } from '@/stores/player'
import { useQueueStore } from '@/stores/queue'
import { useSettingsStore } from '@/stores/settings'
import { AppError, type VideoCardModel, type VideoPartModel } from '@/types/app'
import type { DanmakuMode, DanmakuOverlayItem, DanmakuSettings } from '@/types/danmaku'
import type { PlayMode } from '@/types/queue'

export const PLAYBACK_RATES = [0.5, 0.75, 1, 1.25, 1.5, 2] as const

const LOOP_MIN_SPAN_MS = 500
const AUTO_NEXT_SECONDS = 3
const HISTORY_SAVE_INTERVAL_MS = 15_000
const EQ_PERSIST_DEBOUNCE_MS = 300
const HUD_TOAST_DURATION_MS = 1400

const PLAY_MODE_TOAST: Record<PlayMode, string> = {
  order: '顺序播放',
  loop: '列表循环',
  single: '单曲循环',
  shuffle: '随机播放',
}

export interface UseWebPlayerPageOptions {
  parts?: () => VideoPartModel[]
  nextRelated?: () => VideoCardModel | null
  isBackground?: () => boolean
  onSelectPart?: (partId: string) => void | Promise<void>
  onNavigateVideo?: (videoId: string, options?: { partId?: string; keepFullscreen?: boolean }) => void
}

function mapDanmakuSendError(error: unknown): string {
  const code = error instanceof AppError ? error.code : String(error instanceof Error ? error.message : error)
  if (code.includes('AUTH_REQUIRED') || code.includes('-101') || code.includes('AUTH_EXPIRED')) {
    return '请先登录 B 站账号'
  }
  if (code.includes('36703') || code.includes('RATE_LIMIT')) {
    return '发送过于频繁，请稍后再试'
  }
  if (code.includes('36704')) {
    return '该视频禁止发送弹幕'
  }
  if (code.includes('36701') || code.includes('36702') || code.includes('INVALID_DANMAKU')) {
    return '弹幕内容或长度不符合规范'
  }
  return '弹幕发送失败，请重试'
}

export function useWebPlayerPage(services: NativeServices, options: UseWebPlayerPageOptions = {}) {
  const store = usePlayerStore()
  const settingsStore = useSettingsStore()
  const queueStore = useQueueStore()
  const historyStore = useHistoryStore()

  const snapshot = ref<WebPlayerSnapshot>()
  const volume = ref(1)
  const rate = ref(1)
  const message = ref('')
  const opening = ref(false)
  const wanted = ref(store.playbackIntent)
  const selection = ref<{ videoQualities: number[]; audioQualities: number[]; audioQuality: number }>()
  const nodes = ref<ProcessingNodeSelection[]>([])
  const edges = ref<ProcessingGraphEdge[] | null>(null)

  // Danmaku state
  const danmakuItems = ref<DanmakuOverlayItem[]>([])
  const danmakuSettings = computed(() => settingsStore.settings.danmaku)
  const latestSentDanmaku = ref<DanmakuOverlayItem | null>(null)
  const sentDanmakuCount = ref(0)
  const danmakuSending = ref(false)
  const danmakuError = ref('')
  const danmakuRestoreDraft = ref<{ token: number; text: string } | null>(null)
  let danmakuRequestId = 0

  // Audio effects (10-band EQ) state
  const audioEffects = computed(() => settingsStore.settings.audioEffects)
  let eqPersistTimer: ReturnType<typeof setTimeout> | undefined

  // A-B Practice Loop state
  const loopA = ref<number | null>(null)
  const loopB = ref<number | null>(null)
  const loopCount = ref(0)
  let loopTriggeredEpoch = -1

  // Auto-Next countdown state
  const autoNextTarget = ref<AutoNextTarget | null>(null)
  const autoNextSeconds = ref(0)
  let autoNextTimer: ReturnType<typeof setInterval> | undefined
  let handledEndedEpoch = -1

  // Mute memory + HUD toast + watch history throttle
  let lastNonZeroVolume = 1
  const hudToast = ref<string | null>(null)
  let hudToastTimer: ReturnType<typeof setTimeout> | undefined
  let lastHistorySaveTime = 0

  let fullscreenQueue = Promise.resolve()
  let requestedNativeFullscreen = false

  function showHudToast(text: string) {
    hudToast.value = text
    clearTimeout(hudToastTimer)
    hudToastTimer = setTimeout(() => {
      hudToast.value = null
      hudToastTimer = undefined
    }, HUD_TOAST_DURATION_MS)
  }

  function setFullscreen(enabled: boolean, restore = false) {
    // The player stage is independent of the Android application's system bars.
    store.expanded = enabled
    fullscreenQueue = fullscreenQueue.then(async () => {
      if (!mounted && !restore) return
      if (enabled) requestedNativeFullscreen = true
      await services.player.fullscreen(enabled, restore || !enabled)
      if (!enabled) requestedNativeFullscreen = false
    }).catch(() => {
      if (mounted) {
        store.expanded = false
        message.value = '暂时无法切换全屏。'
      }
    })
    return fullscreenQueue
  }

  const systemMedia = 'mediaSession' in navigator ? navigator.mediaSession : undefined
  let systemAnchor: { position: number; rate: number; time: number; state: string; epoch: number } | undefined

  function publishSystemMedia(value: WebPlayerSnapshot) {
    if (!systemMedia) return
    const state = value.state === 'playing' ? 'playing' : 'paused'
    systemMedia.playbackState = state
    const now = performance.now()
    const position = value.positionMs / 1000
    const predicted = systemAnchor
      ? systemAnchor.position + (systemAnchor.state === 'playing' ? ((now - systemAnchor.time) * systemAnchor.rate) / 1000 : 0)
      : -1
    if (
      !systemAnchor ||
      systemAnchor.epoch !== value.epoch ||
      systemAnchor.state !== state ||
      systemAnchor.rate !== value.rate ||
      Math.abs(predicted - position) > 0.5
    ) {
      if (value.durationMs > 0) {
        systemMedia.setPositionState({
          duration: value.durationMs / 1000,
          playbackRate: value.rate,
          position: Math.min(position, value.durationMs / 1000),
        })
      }
      systemAnchor = { position, rate: value.rate, time: now, state, epoch: value.epoch }
    }
  }

  function currentParts(): VideoPartModel[] {
    return options.parts?.() ?? []
  }

  function currentPositionMs(): number {
    return snapshot.value?.positionMs ?? store.session?.positionMs ?? 0
  }

  function currentDurationMs(): number {
    return snapshot.value?.durationMs || store.session?.durationMs || 0
  }

  let lastSessionMeta: {
    videoId: string
    partId: string
    title: string
    authorName: string
    authorId: string | null
    coverId: string
    durationMs: number
  } | null = null

  function rememberSessionMeta() {
    const s = store.session
    if (!s) return
    lastSessionMeta = {
      videoId: s.videoId,
      partId: s.partId,
      title: s.title,
      authorName: s.authorName,
      authorId: store.videoContext?.videoId === s.videoId ? (store.videoContext.detail?.authorId ?? null) : null,
      coverId: store.videoContext?.videoId === s.videoId ? store.videoContext.posterUrl : '',
      durationMs: s.durationMs,
    }
  }

  function saveWatchHistory(force = false, explicitPositionMs?: number) {
    rememberSessionMeta()
    const session = store.session ?? lastSessionMeta
    if (!session) return
    const pos = Math.max(0, Math.round(explicitPositionMs ?? currentPositionMs()))
    if (pos <= 1000 && !force) return
    if (pos <= 0) return
    const now = Date.now()
    if (!force && now - lastHistorySaveTime < HISTORY_SAVE_INTERVAL_MS) return
    lastHistorySaveTime = now

    const coverId =
      store.videoContext?.videoId === session.videoId
        ? store.videoContext.posterUrl
        : (lastSessionMeta?.videoId === session.videoId ? lastSessionMeta.coverId : '')
    const authorId =
      store.videoContext?.videoId === session.videoId
        ? (store.videoContext.detail?.authorId ?? null)
        : (lastSessionMeta?.videoId === session.videoId ? lastSessionMeta.authorId : null)
    historyStore.upsertWatchHistory({
      videoId: session.videoId,
      partId: session.partId,
      title: session.title,
      authorName: session.authorName,
      authorId,
      coverId,
      durationMs: session.durationMs,
      positionMs: pos,
      watchedAt: Math.floor(now / 1000),
    })

    if (services.history?.upsert) {
      void services.history.upsert({
        videoId: session.videoId,
        partId: session.partId,
        title: session.title,
        authorName: session.authorName,
        coverId: coverId || undefined,
        durationMs: session.durationMs,
        positionMs: pos,
      }).catch(() => {})
    }
  }

  async function loadDanmaku(partId?: string) {
    const reqId = ++danmakuRequestId
    latestSentDanmaku.value = null
    sentDanmakuCount.value = 0
    danmakuError.value = ''
    if (!partId || !services.danmaku?.list) {
      danmakuItems.value = []
      return
    }
    try {
      const result = await services.danmaku.list(partId)
      if (mounted && reqId === danmakuRequestId) {
        danmakuItems.value = result.items
      }
    } catch {
      if (mounted && reqId === danmakuRequestId) {
        danmakuItems.value = []
      }
    }
  }

  function cancelAutoNext() {
    clearInterval(autoNextTimer)
    autoNextTimer = undefined
    autoNextTarget.value = null
    autoNextSeconds.value = 0
  }

  function navigateToTarget(target: AutoNextTarget) {
    cancelAutoNext()
    const keepFullscreen = store.expanded
    if (options.onNavigateVideo) {
      options.onNavigateVideo(target.videoId, { partId: target.partId, keepFullscreen })
      return
    }
    if (target.partId && services.playback?.create) {
      void services.playback.create({ videoId: target.videoId, partId: target.partId })
        .then((nextSession) => store.replace(nextSession))
        .catch(() => {})
    }
  }

  function confirmAutoNext() {
    const target = autoNextTarget.value
    if (!target) return
    navigateToTarget(target)
  }

  function startAutoNextCountdown(target: AutoNextTarget) {
    if (options.isBackground?.()) {
      navigateToTarget(target)
      return
    }
    cancelAutoNext()
    autoNextTarget.value = target
    autoNextSeconds.value = AUTO_NEXT_SECONDS
    autoNextTimer = setInterval(() => {
      if (autoNextSeconds.value <= 1) {
        confirmAutoNext()
      } else {
        autoNextSeconds.value -= 1
      }
    }, 1000)
  }

  async function selectPart(partId: string) {
    cancelAutoNext()
    clearLoopState(false)
    if (options.onSelectPart) {
      await options.onSelectPart(partId)
      return
    }
    const session = store.session
    if (!session || !services.playback?.create) return
    const prepared = store.videoContext?.videoId === session.videoId ? (store.videoContext.detail ?? undefined) : undefined
    try {
      const next = await services.playback.create({ videoId: session.videoId, partId }, prepared)
      store.replace(next)
    } catch (error) {
      await report(error)
    }
  }

  function clearLoopState(toast = true) {
    loopA.value = null
    loopB.value = null
    loopCount.value = 0
    loopTriggeredEpoch = -1
    if (toast) showHudToast('已清除 A-B 循环')
  }

  function handleEnded(value: WebPlayerSnapshot) {
    if (handledEndedEpoch === value.epoch) return
    handledEndedEpoch = value.epoch

    // 1. Single-track repeat
    if (queueStore.playMode === 'single') {
      wanted.value = true
      store.playbackIntent = true
      void action(() => services.player.play())
      return
    }

    // 2. Next part in current video
    const parts = currentParts()
    const partIndex = parts.findIndex((p) => p.partId === store.session?.partId)
    if (partIndex >= 0 && partIndex + 1 < parts.length) {
      const nextPart = parts[partIndex + 1]!
      void selectPart(nextPart.partId)
      return
    }

    // 3. Next item in playback queue
    if (queueStore.items.length > 0) {
      const next = queueStore.nextItem()
      if (next) {
        startAutoNextCountdown({
          videoId: next.videoId,
          partId: next.partId,
          title: next.title,
          authorName: next.authorName,
          coverId: next.coverId,
        })
        return
      }
    }

    // 4. Auto-next to related recommendation
    if (queueStore.autoNext) {
      const related = options.nextRelated?.() ?? null
      if (related) {
        startAutoNextCountdown({
          videoId: related.videoId,
          title: related.title,
          authorName: related.authorName,
          coverId: related.coverId,
        })
      }
    }
  }

  let pendingSeek = 0
  let mounted = false
  let generation = 0
  let operationRevision = 0
  let poll: ReturnType<typeof setTimeout> | undefined

  function accept(value: WebPlayerSnapshot) {
    const recovered = !!snapshot.value?.error && !value.error
    snapshot.value = value
    publishSystemMedia(value)
    volume.value = value.volume
    if (value.volume > 0) lastNonZeroVolume = value.volume
    rate.value = value.rate
    if (value.nodes) nodes.value = value.nodes
    if (value.edges !== undefined) edges.value = value.edges
    const session = store.session
    if (session) {
      session.positionMs = value.positionMs
      session.durationMs = value.durationMs || session.durationMs
      session.playing = value.state === 'playing'
    }
    if (!opening.value) {
      wanted.value = value.desired === 'playing'
      store.playbackIntent = wanted.value
    }
    if (value.error) message.value = userMessage(value.error)
    else if (recovered) message.value = ''

    // Periodic watch-history save during active playback
    if (value.state === 'playing' && value.positionMs > 1000) {
      saveWatchHistory(false, value.positionMs)
    }

    // Priority 1: A-B Practice Loop (guarded once per epoch)
    if (
      !opening.value &&
      loopA.value !== null &&
      loopB.value !== null &&
      (wanted.value || value.state === 'ended') &&
      (value.positionMs >= loopB.value || value.state === 'ended')
    ) {
      if (loopTriggeredEpoch !== value.epoch) {
        loopTriggeredEpoch = value.epoch
        loopCount.value += 1
        const targetA = loopA.value
        if (value.state === 'ended') {
          wanted.value = true
          store.playbackIntent = true
          void action(async () => {
            await services.player.seek(targetA)
            return services.player.play()
          })
        } else {
          void action(() => services.player.seek(targetA))
        }
      }
      return
    }

    // Priority 2: End-of-track auto-next / queue progression (guarded once per epoch)
    if (!opening.value && value.state === 'ended') {
      handleEnded(value)
    }
  }

  function userMessage(error: unknown) {
    const code = error instanceof Error ? error.message : String(error)
    return code.includes('PLUGIN_ORDER_CONFLICT')
      ? '插件的处理顺序存在冲突，请调整后重试。'
      : code.includes('GRAPH_') || code.includes('PLUGIN_PLAN_')
        ? '这些播放效果暂时无法组合，请调整后重试。'
        : '暂时无法播放，请重试。'
  }

  async function report(error: unknown) {
    const initial = userMessage(error)
    message.value = initial
    const conflict = String(error instanceof Error ? error.message : error).match(/PLUGIN_ORDER_CONFLICT:([a-zA-Z0-9._,-]+)/)?.[1]
    if (!conflict) return
    try {
      const { items } = await services.plugins.list()
      const ids = new Set(conflict.split(','))
      const names = items.filter(p => ids.has(p.manifest.id)).map(p => `「${p.manifest.name}」`)
      if (names.length && message.value === initial) message.value = `${names.join('与')}的顺序要求存在冲突，当前播放未更改。`
    } catch {}
  }

  async function observe(current: number) {
    if (!mounted || current !== generation) return
    const revision = operationRevision
    try {
      const value = await services.player.snapshot()
      if (mounted && current === generation && revision === operationRevision && !opening.value) accept(value)
    } catch (error) {
      if (current === generation) void report(error)
    }
    if (mounted && current === generation) {
      const loopActive = wanted.value && loopA.value !== null && loopB.value !== null
      const interval = loopActive ? 45 : wanted.value || opening.value ? 100 : 500
      poll = setTimeout(() => void observe(current), interval)
    }
  }

  async function bind(positionMs = store.session?.positionMs ?? 0, quality = store.session?.quality ?? 80, audioQuality = selection.value?.audioQuality) {
    const session = store.session
    if (!session) return
    const current = ++generation
    pendingSeek = positionMs
    handledEndedEpoch = -1
    loopTriggeredEpoch = -1
    cancelAutoNext()
    clearTimeout(poll)
    opening.value = true
    wanted.value = store.playbackIntent
    message.value = ''
    snapshot.value = undefined
    if (queueStore.items.length > 0) {
      if (!queueStore.setCurrentByVideo(session.videoId, session.partId)) {
        queueStore.setCurrentByVideo(session.videoId)
      }
    }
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
    } catch (error) {
      if (current === generation) {
        opening.value = false
        void report(error)
      }
    }
  }

  async function action(operation: () => Promise<WebPlayerSnapshot>) {
    message.value = ''
    const current = generation
    const revision = ++operationRevision
    try {
      const result = await operation()
      if (mounted && current === generation && revision === operationRevision) accept(result)
      return true
    } catch (error) {
      if (current === generation) await report(error)
      return false
    }
  }

  const actions = {
    togglePlayback() {
      cancelAutoNext()
      wanted.value = !wanted.value
      store.playbackIntent = wanted.value
      if (!wanted.value) saveWatchHistory(true)
      if (!opening.value) {
        if (wanted.value && snapshot.value?.state === 'idle') void bind(0)
        else void action(() => (wanted.value ? services.player.play() : services.player.pause()))
      }
    },
    seek(positionMs: number) {
      cancelAutoNext()
      const maxDuration = currentDurationMs()
      const target = Math.max(0, Math.min(positionMs, maxDuration || positionMs))
      saveWatchHistory(true, target)
      if (opening.value) {
        pendingSeek = target
        if (store.session) store.session.positionMs = target
        return Promise.resolve()
      }
      return action(() => services.player.seek(target))
    },
    retryPlayback() {
      store.playbackIntent = true
      return bind()
    },
    changeQuality(value: number) {
      if (store.session) store.session.quality = value
      return bind(store.session?.positionMs ?? 0, value)
    },
    changeAudioQuality(value: number) {
      return bind(store.session?.positionMs ?? 0, store.session?.quality ?? 80, value)
    },
    setVolume(value: number) {
      const clamped = Math.max(0, Math.min(1, value))
      if (clamped > 0) lastNonZeroVolume = clamped
      volume.value = clamped
      return action(() => services.player.volume(volume.value))
    },
    toggleMute() {
      if (volume.value > 0) {
        lastNonZeroVolume = volume.value
        showHudToast('已静音')
        return actions.setVolume(0)
      }
      const restored = lastNonZeroVolume > 0 ? lastNonZeroVolume : 1
      showHudToast(`音量 ${Math.round(restored * 100)}%`)
      return actions.setVolume(restored)
    },
    adjustVolume(delta: number) {
      const next = Math.max(0, Math.min(1, Math.round((volume.value + delta) * 100) / 100))
      showHudToast(next === 0 ? '已静音' : `音量 ${Math.round(next * 100)}%`)
      return actions.setVolume(next)
    },
    cyclePlaybackRate() {
      const index = PLAYBACK_RATES.indexOf(rate.value as (typeof PLAYBACK_RATES)[number])
      const next = PLAYBACK_RATES[(index + 1) % PLAYBACK_RATES.length]!
      return actions.setPlaybackRate(next)
    },
    stepPlaybackRate(delta: -1 | 1) {
      const currentIndex = PLAYBACK_RATES.findIndex((r) => Math.abs(r - rate.value) < 0.01)
      const baseIndex = currentIndex >= 0 ? currentIndex : PLAYBACK_RATES.indexOf(1)
      const nextIndex = Math.max(0, Math.min(PLAYBACK_RATES.length - 1, baseIndex + delta))
      return actions.setPlaybackRate(PLAYBACK_RATES[nextIndex]!)
    },
    setPlaybackRate(value: number) {
      rate.value = value
      showHudToast(`倍速 ${value}×`)
      return action(() => services.player.rate(value))
    },
    setVisibility(visible: boolean) {
      if (typeof services.player?.visibility === 'function') {
        return services.player.visibility(visible).catch(() => undefined)
      }
      return Promise.resolve(undefined)
    },
    toggleDanmaku() {
      const nextEnabled = !settingsStore.settings.danmaku.enabled
      actions.updateDanmaku({ enabled: nextEnabled })
      showHudToast(nextEnabled ? '弹幕已开' : '弹幕已关')
    },
    updateDanmaku(patch: Partial<DanmakuSettings>) {
      const next: DanmakuSettings = { ...settingsStore.settings.danmaku, ...patch }
      settingsStore.patch({ danmaku: next })
      if (services.settings?.update) {
        void services.settings.update({ danmaku: next }).catch(() => {})
      }
    },
    async sendDanmaku(payload: { text: string; color?: string; mode?: DanmakuMode }) {
      const session = store.session
      const trimmed = payload.text.trim()
      if (!session || !trimmed || trimmed.length > 100 || danmakuSending.value) return false

      const wasDisabled = !settingsStore.settings.danmaku.enabled
      if (wasDisabled) {
        actions.updateDanmaku({ enabled: true })
      }

      const timeMs = Math.max(0, Math.round(currentPositionMs()))
      const color = payload.color ?? '#FFFFFF'
      const mode: DanmakuMode = payload.mode ?? 1
      const optimistic: DanmakuOverlayItem = {
        id: `local-${crypto.randomUUID()}`,
        timeMs,
        mode,
        fontSize: 25,
        color,
        text: trimmed,
        isSelf: true,
      }

      latestSentDanmaku.value = optimistic
      sentDanmakuCount.value += 1
      danmakuSending.value = true
      danmakuError.value = ''

      try {
        if (typeof services.danmaku?.send === 'function') {
          await services.danmaku.send({
            cid: session.partId,
            partId: session.partId,
            videoId: session.videoId,
            bvid: session.videoId,
            text: trimmed,
            timeMs,
            color,
            mode,
            fontSize: 25,
          })
        }
        showHudToast(wasDisabled ? '已发送（已开启弹幕）' : '弹幕已发送')
        return true
      } catch (error) {
        sentDanmakuCount.value = Math.max(0, sentDanmakuCount.value - 1)
        danmakuError.value = mapDanmakuSendError(error)
        danmakuRestoreDraft.value = { token: Date.now(), text: trimmed }
        return false
      } finally {
        danmakuSending.value = false
      }
    },
    async updateAudioEffects(patch: Partial<AudioEffectsConfig>) {
      const optimistic = normalizeAudioEffects(patch, settingsStore.settings.audioEffects)
      settingsStore.patch({ audioEffects: optimistic })
      try {
        if (services.player?.audioEffects) {
          const applied = await services.player.audioEffects(patch)
          settingsStore.patch({ audioEffects: applied })
        }
      } catch {}
      clearTimeout(eqPersistTimer)
      eqPersistTimer = setTimeout(() => {
        eqPersistTimer = undefined
        if (services.settings?.update) {
          void services.settings.update({ audioEffects: settingsStore.settings.audioEffects }).catch(() => {})
        }
      }, EQ_PERSIST_DEBOUNCE_MS)
    },
    setLoopA(ms?: number) {
      const maxDur = currentDurationMs()
      const raw = ms ?? currentPositionMs()
      const pos = Math.max(0, maxDur > 0 ? Math.min(raw, maxDur) : raw)
      if (loopB.value !== null && pos > loopB.value - LOOP_MIN_SPAN_MS) {
        if (pos >= loopB.value + LOOP_MIN_SPAN_MS) {
          const oldB = loopB.value
          loopA.value = oldB
          loopB.value = pos
        } else {
          loopA.value = pos
          const adjustedB = pos + LOOP_MIN_SPAN_MS
          loopB.value = maxDur > 0 ? Math.min(maxDur, adjustedB) : adjustedB
        }
      } else {
        loopA.value = pos
      }
      loopTriggeredEpoch = -1
      showHudToast(loopB.value !== null ? 'A-B 循环已开启' : `A 点 ${duration(loopA.value)}`)
    },
    setLoopB(ms?: number) {
      const maxDur = currentDurationMs()
      const raw = ms ?? currentPositionMs()
      const pos = Math.max(0, maxDur > 0 ? Math.min(raw, maxDur) : raw)
      if (loopA.value === null) {
        loopB.value = pos
        loopTriggeredEpoch = -1
        showHudToast(`B 点 ${duration(pos)}`)
        return
      }
      if (pos < loopA.value) {
        const oldA = loopA.value
        loopA.value = pos
        const swappedB = Math.max(pos + LOOP_MIN_SPAN_MS, oldA)
        loopB.value = maxDur > 0 ? Math.min(maxDur, swappedB) : swappedB
      } else {
        const clampedB = Math.max(loopA.value + LOOP_MIN_SPAN_MS, pos)
        loopB.value = maxDur > 0 ? Math.min(maxDur, clampedB) : clampedB
      }
      loopTriggeredEpoch = -1
      showHudToast('A-B 循环已开启')
    },
    clearLoop() {
      clearLoopState(true)
    },
    nudgeLoopA(deltaMs: number) {
      if (loopA.value === null) return
      const maxA = loopB.value !== null ? loopB.value - LOOP_MIN_SPAN_MS : (currentDurationMs() || Infinity)
      loopA.value = Math.max(0, Math.min(maxA, loopA.value + deltaMs))
      loopTriggeredEpoch = -1
    },
    nudgeLoopB(deltaMs: number) {
      if (loopB.value === null) return
      const minB = loopA.value !== null ? loopA.value + LOOP_MIN_SPAN_MS : LOOP_MIN_SPAN_MS
      const maxB = currentDurationMs() > 0 ? currentDurationMs() : Infinity
      loopB.value = Math.max(minB, Math.min(maxB, loopB.value + deltaMs))
      loopTriggeredEpoch = -1
    },
    cycleLoop() {
      if (loopA.value === null) actions.setLoopA()
      else if (loopB.value === null) actions.setLoopB()
      else actions.clearLoop()
    },
    selectPart,
    selectQueueItem(index: number) {
      const item = queueStore.items[index]
      if (!item) return
      queueStore.currentIndex = index
      if (store.session?.videoId === item.videoId && item.partId !== store.session.partId) {
        void selectPart(item.partId)
        return
      }
      navigateToTarget({
        videoId: item.videoId,
        partId: item.partId,
        title: item.title,
        authorName: item.authorName,
        coverId: item.coverId,
      })
    },
    removeQueueItem(index: number) {
      queueStore.removeAt(index)
    },
    clearQueue() {
      queueStore.clear()
    },
    cyclePlayMode() {
      const mode = queueStore.cyclePlayMode()
      settingsStore.patch({ playMode: mode })
      showHudToast(PLAY_MODE_TOAST[mode])
      if (services.settings?.update) {
        void services.settings.update({ playMode: mode }).catch(() => {})
      }
    },
    toggleAutoNext(enabled: boolean) {
      queueStore.setAutoNext(enabled)
      settingsStore.patch({ autoNext: enabled })
      if (services.settings?.update) {
        void services.settings.update({ autoNext: enabled }).catch(() => {})
      }
    },
    playNext() {
      cancelAutoNext()
      const parts = currentParts()
      const partIndex = parts.findIndex((p) => p.partId === store.session?.partId)
      if (partIndex >= 0 && partIndex + 1 < parts.length) {
        void selectPart(parts[partIndex + 1]!.partId)
        return
      }
      if (queueStore.items.length > 0) {
        const next = queueStore.nextItem({ manual: true })
        if (next) {
          navigateToTarget({
            videoId: next.videoId,
            partId: next.partId,
            title: next.title,
            authorName: next.authorName,
            coverId: next.coverId,
          })
          return
        }
      }
      const related = options.nextRelated?.() ?? null
      if (related) {
        navigateToTarget({
          videoId: related.videoId,
          title: related.title,
          authorName: related.authorName,
          coverId: related.coverId,
        })
      }
    },
    playPrev() {
      cancelAutoNext()
      const parts = currentParts()
      const partIndex = parts.findIndex((p) => p.partId === store.session?.partId)
      if (partIndex > 0) {
        void selectPart(parts[partIndex - 1]!.partId)
        return
      }
      if (queueStore.items.length > 0) {
        const prev = queueStore.prevItem()
        if (prev) {
          navigateToTarget({
            videoId: prev.videoId,
            partId: prev.partId,
            title: prev.title,
            authorName: prev.authorName,
            coverId: prev.coverId,
          })
        }
      }
    },
    confirmAutoNext,
    cancelAutoNext,
    showHudToast,
    async setNodes(value: ProcessingNodeSelection[]) {
      if (!await action(() => services.player.setNodes(value, snapshot.value?.graphRevision))) throw new Error(message.value)
    },
    async setGraph(value: ProcessingNodeSelection[], connections: ProcessingGraphEdge[], revision?: number) {
      if (await action(() => services.player.setGraph(value, connections, revision ?? snapshot.value?.graphRevision))) {
        nodes.value = value
        edges.value = connections
      } else {
        throw new Error(message.value)
      }
    },
    fullscreen() {
      return setFullscreen(!store.expanded)
    },
    exitFullscreen() {
      return setFullscreen(false, true)
    },
    report,
  }

  function mediaCommand(command: MobileMediaCommand, positionMs?: number) {
    if (command === 'seek' && positionMs !== undefined) void actions.seek(positionMs)
    else if ((command === 'play' && !wanted.value) || ((command === 'pause' || command === 'stop') && wanted.value)) actions.togglePlayback()
  }

  onMounted(() => {
    mounted = true
    window.__miaoMobileMediaCommand = mediaCommand
    store.attached = !!store.session
    if (systemMedia) {
      systemMedia.metadata = new MediaMetadata({ title: store.session?.title ?? '', artist: store.session?.authorName ?? '' })
      systemMedia.setActionHandler('play', () => {
        if (snapshot.value?.state === 'idle') {
          store.playbackIntent = true
          void bind(0)
        } else {
          void action(() => services.player.play())
        }
      })
      systemMedia.setActionHandler('pause', () => { void action(() => services.player.pause()) })
      systemMedia.setActionHandler('stop', () => { void action(() => services.player.stop()) })
      systemMedia.setActionHandler('seekto', event => { if (event.seekTime !== undefined) void actions.seek(event.seekTime * 1000) })
      systemMedia.setActionHandler('seekbackward', event => { void actions.seek((snapshot.value?.positionMs ?? 0) - (event.seekOffset ?? 10) * 1000) })
      systemMedia.setActionHandler('seekforward', event => { void actions.seek((snapshot.value?.positionMs ?? 0) + (event.seekOffset ?? 10) * 1000) })
      systemMedia.setActionHandler('nexttrack', () => { actions.playNext() })
      systemMedia.setActionHandler('previoustrack', () => { actions.playPrev() })
    }
    void loadDanmaku(store.session?.partId)
    void services.player.graph()
      .then(value => { nodes.value = value.nodes; edges.value = value.edges ?? null })
      .then(() => bind())
      .catch(report)
  })

  watch(() => store.session?.sessionId, () => {
    clearLoopState(false)
    cancelAutoNext()
    if (mounted) {
      store.attached = !!store.session
      if (systemMedia && store.session) {
        systemMedia.metadata = new MediaMetadata({ title: store.session.title, artist: store.session.authorName })
      }
      void bind()
    }
  })

  watch(() => store.session?.partId, (partId) => {
    if (mounted) void loadDanmaku(partId)
  })

  const bufferedMs = computed(() => {
    const ranges = snapshot.value?.readyRanges
    if (!ranges) return 0
    const audioEnd = ranges[0]?.[1] ?? 0
    const videoEnd = ranges[1]?.[1] ?? 0
    const endUs = audioEnd > 0 && videoEnd > 0 ? Math.min(audioEnd, videoEnd) : Math.max(audioEnd, videoEnd)
    return Math.max(0, endUs / 1000)
  })

  const canPrev = computed(() => {
    const parts = currentParts()
    const partIndex = parts.findIndex((p) => p.partId === store.session?.partId)
    return partIndex > 0 || queueStore.hasPrev
  })

  const canNext = computed(() => {
    const parts = currentParts()
    const partIndex = parts.findIndex((p) => p.partId === store.session?.partId)
    return (partIndex >= 0 && partIndex + 1 < parts.length) || queueStore.hasNext || !!options.nextRelated?.()
  })

  const playbackBuffering = computed(
    () => opening.value || ['preparing', 'seeking', 'buffering'].includes(snapshot.value?.state ?? ''),
  )

  watchEffect(() => {
    rememberSessionMeta()
    store.syncRuntime({
      buffering: playbackBuffering.value,
      playbackError: message.value,
      loopActive: loopA.value !== null && loopB.value !== null,
      canPrev: canPrev.value,
      canNext: canNext.value,
    })
  })

  onUnmounted(() => {
    saveWatchHistory(true)
    mounted = false
    generation++
    clearTimeout(poll)
    clearTimeout(hudToastTimer)
    cancelAutoNext()
    if (eqPersistTimer) {
      clearTimeout(eqPersistTimer)
      eqPersistTimer = undefined
      if (services.settings?.update) {
        void services.settings.update({ audioEffects: settingsStore.settings.audioEffects }).catch(() => {})
      }
    }
    if (systemMedia) {
      for (const actionName of ['play', 'pause', 'stop', 'seekto', 'seekbackward', 'seekforward', 'nexttrack', 'previoustrack'] as MediaSessionAction[]) {
        systemMedia.setActionHandler(actionName, null)
      }
      systemMedia.playbackState = 'none'
      systemMedia.metadata = null
    }
    store.attached = false
    store.expanded = false
    if (requestedNativeFullscreen) void setFullscreen(false, true)
    if (window.__miaoMobileMediaCommand === mediaCommand) delete window.__miaoMobileMediaCommand
    void services.player.stop().finally(() => services.player.detachVideo()).catch(() => {})
  })

  return {
    actions,
    vm: computed(() => ({
      session: store.session
        ? {
            ...store.session,
            positionLabel: duration(store.session.positionMs),
            durationLabel: duration(store.session.durationMs),
            qualityLabel: videoQuality(store.session.quality),
            nextQuality: 80,
          }
        : null,
      epoch: snapshot.value?.epoch ?? 0,
      outputGeneration: snapshot.value?.outputGeneration ?? 0,
      videoWidth: snapshot.value?.videoWidth,
      videoHeight: snapshot.value?.videoHeight,
      videoQualities: (selection.value?.videoQualities ?? []).map(value => ({ value, label: videoQuality(value) })).reverse(),
      audioQualities: (selection.value?.audioQualities ?? []).map(value => ({ value, label: audioQuality(value) })).reverse(),
      audioQuality: selection.value?.audioQuality ?? 0,
      fullscreen: store.expanded,
      qualityPending: opening.value,
      playbackBuffering: playbackBuffering.value,
      waitReason: snapshot.value?.waitReason ?? undefined,
      playbackError: message.value,
      playbackFailed: snapshot.value?.state === 'error',
      desiredPlaying: wanted.value,
      volume: volume.value,
      volumeLabel: `${Math.round(volume.value * 100)}%`,
      rate: rate.value,
      playbackRates: PLAYBACK_RATES,
      playbackRateLabel: `${rate.value}×`,
      bufferedMs: bufferedMs.value,
      nodes: nodes.value,
      edges: edges.value,
      graphRevision: snapshot.value?.graphRevision ?? 0,
      danmakuItems: danmakuItems.value,
      danmakuCount: danmakuItems.value.length + sentDanmakuCount.value,
      danmakuSettings: danmakuSettings.value,
      latestSentDanmaku: latestSentDanmaku.value,
      danmakuSending: danmakuSending.value,
      danmakuError: danmakuError.value,
      danmakuRestoreDraft: danmakuRestoreDraft.value,
      audioEffects: audioEffects.value,
      loopA: loopA.value,
      loopB: loopB.value,
      loopCount: loopCount.value,
      parts: currentParts(),
      queueItems: queueStore.items,
      currentQueueIndex: queueStore.currentIndex,
      playMode: queueStore.playMode,
      autoNext: queueStore.autoNext,
      autoNextTarget: autoNextTarget.value,
      autoNextSeconds: autoNextSeconds.value,
      canPrev: canPrev.value,
      canNext: canNext.value,
      hudToast: hudToast.value,
    })),
  }
}

function duration(ms: number) {
  const safe = Math.max(0, ms)
  return `${Math.floor(safe / 60000)}:${String(Math.floor((safe % 60000) / 1000)).padStart(2, '0')}`
}

function videoQuality(value: number) {
  return ({
    6: '240P',
    16: '360P',
    32: '480P',
    64: '720P',
    74: '720P 60帧',
    80: '1080P',
    112: '1080P 高码率',
    116: '1080P 60帧',
    120: '4K',
    125: 'HDR',
    126: '杜比视界',
    127: '8K',
  } as Record<number, string>)[value] ?? `画质 ${value}`
}

function audioQuality(value: number) {
  return ({
    30216: '标准 · AAC',
    30232: '较高 · AAC',
    30280: '高品质 · AAC',
  } as Record<number, string>)[value] ?? `音轨 ${value}`
}
