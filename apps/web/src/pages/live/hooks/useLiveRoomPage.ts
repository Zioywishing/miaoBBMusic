import { computed, getCurrentInstance, isRef, onBeforeUnmount, onDeactivated, ref, watch, type Ref } from 'vue'
import { LiveDanmakuClient, type LiveDanmakuClientOptions, type LiveDanmakuStatus } from '@/playback/LiveDanmakuClient'
import { LiveStreamPlayer, type LiveStreamPlayerState } from '@/playback/LiveStreamPlayer'
import type { NativeServices } from '@/services/NativeServices'
import { useAuthStore } from '@/stores/auth'
import { useBlocklistStore } from '@/stores/blocklist'
import { usePlayerStore } from '@/stores/player'
import { useSettingsStore } from '@/stores/settings'
import { AppError } from '@/types/app'
import type { DanmakuOverlayItem, DanmakuSettings } from '@/types/danmaku'
import type { LiveChatMessage, LivePlayInfo, LivePlayLine, LiveQualityOption, LiveRoomDetail } from '@/types/live'

export const MAX_LIVE_CHAT_MESSAGES = 200
const UPTIME_TICK_MS = 60_000

export interface UseLiveRoomPageOptions {
  webSocketCtor?: LiveDanmakuClientOptions['webSocketCtor']
  heartbeatIntervalMs?: number
}

export interface LiveRoomViewModel {
  roomId: number
  status: 'loading' | 'ready' | 'error'
  errorMessage: string | null
  detail: LiveRoomDetail | null
  isLive: boolean
  onlineLabel: string
  uptimeLabel: string
  playerState: LiveStreamPlayerState
  streamError: string
  paused: boolean
  muted: boolean
  volume: number
  fullscreen: boolean
  enablePlayerGestures: boolean
  currentQn: number
  acceptQn: LiveQualityOption[]
  lines: LivePlayLine[]
  currentLineIndex: number
  currentLineLabel: string
  nextFallbackLine: LivePlayLine | null
  showDanmakuFeature: boolean
  danmakuEnabled: boolean
  danmakuSettings: DanmakuSettings
  danmakuStatus: LiveDanmakuStatus
  latestOverlayItem: DanmakuOverlayItem | null
  messages: LiveChatMessage[]
  authenticated: boolean
  chatDraft: string
  sendingChat: boolean
  chatFeedback: string
  following: boolean
  followPending: boolean
}

export function formatLiveUptime(liveStartTs: number | null | undefined, nowMs = Date.now()): string {
  if (typeof liveStartTs !== 'number' || !Number.isFinite(liveStartTs) || liveStartTs <= 0) return ''
  const startMs = liveStartTs < 1_000_000_000_000 ? liveStartTs * 1_000 : liveStartTs
  const diffSec = Math.max(0, Math.floor((nowMs - startMs) / 1_000))
  const totalMinutes = Math.floor(diffSec / 60)
  if (totalMinutes < 1) return '不足 1 分'
  const hours = Math.floor(totalMinutes / 60)
  const mins = totalMinutes % 60
  if (hours === 0) return `${mins} 分`
  if (mins === 0) return `${hours} 小时`
  return `${hours} 小时 ${mins} 分`
}

function collectSourceIds(playInfo: LivePlayInfo): string[] {
  const ids = new Set<string>()
  if (playInfo.sourceId?.trim()) ids.add(playInfo.sourceId.trim())
  if (Array.isArray(playInfo.lines)) {
    for (const line of playInfo.lines) {
      if (line?.sourceId?.trim()) ids.add(line.sourceId.trim())
    }
  }
  return [...ids]
}

function normalizePlayLines(playInfo: LivePlayInfo): LivePlayLine[] {
  if (Array.isArray(playInfo.lines) && playInfo.lines.length > 0) {
    return playInfo.lines
      .filter((line) => Boolean(line?.streamUrl?.trim()))
      .map((line, idx) => ({
        index: idx,
        label: line.label?.trim() || (idx === 0 ? '主线' : `线路 ${idx + 1}`),
        sourceId: line.sourceId?.trim() || playInfo.sourceId,
        streamUrl: line.streamUrl.trim(),
      }))
  }
  if (playInfo.streamUrl?.trim()) {
    return [
      {
        index: 0,
        label: '主线',
        sourceId: playInfo.sourceId,
        streamUrl: playInfo.streamUrl.trim(),
      },
    ]
  }
  return []
}

export function useLiveRoomPage(
  services: NativeServices,
  roomIdSource: number | string | Ref<number | string>,
  navigate: (path: string) => void,
  options: UseLiveRoomPageOptions = {},
) {
  const authStore = useAuthStore()
  const blocklistStore = useBlocklistStore()
  const playerStore = usePlayerStore()
  const settingsStore = useSettingsStore()

  const rawRoomRef = isRef(roomIdSource) ? roomIdSource : ref(roomIdSource)
  const numericRoomId = computed(() => {
    const val = typeof rawRoomRef.value === 'number'
      ? rawRoomRef.value
      : Number.parseInt(String(rawRoomRef.value).trim(), 10)
    return Number.isSafeInteger(val) && val > 0 ? val : 0
  })

  const status = ref<'loading' | 'ready' | 'error'>('loading')
  const errorMessage = ref<string | null>(null)
  const detail = ref<LiveRoomDetail | null>(null)
  const onlineCount = ref(0)
  const nowTickMs = ref(Date.now())
  const playerState = ref<LiveStreamPlayerState>('idle')
  const streamError = ref('')
  const paused = ref(false)
  const muted = ref(false)
  const volume = ref(1)
  const fullscreen = ref(false)
  const currentQn = ref(10_000)
  const acceptQn = ref<LiveQualityOption[]>([])
  const lines = ref<LivePlayLine[]>([])
  const currentLineIndex = ref(0)
  const triedLineIndices = ref<Set<number>>(new Set())
  const danmakuEnabled = ref(true)
  const danmakuStatus = ref<LiveDanmakuStatus>('disconnected')
  const latestOverlayItem = ref<DanmakuOverlayItem | null>(null)
  const messages = ref<LiveChatMessage[]>([])
  const chatDraft = ref('')
  const sendingChat = ref(false)
  const chatFeedback = ref('')
  const following = ref(false)
  const followPending = ref(false)

  let loadToken = 0
  let activeSourceId: string | null = null
  let activeSourceIds: string[] = []
  let activeStreamUrl = ''
  let videoEl: HTMLVideoElement | null = null
  let livePlayer: LiveStreamPlayer | null = null
  let liveDanmaku: LiveDanmakuClient | null = null
  let uptimeTimer: ReturnType<typeof setInterval> | null = null
  let selfMsgSeq = 0

  function stopUptimeTimer() {
    if (uptimeTimer !== null) {
      clearInterval(uptimeTimer)
      uptimeTimer = null
    }
  }

  function startUptimeTimerIfNeeded(info: LiveRoomDetail | null) {
    stopUptimeTimer()
    nowTickMs.value = Date.now()
    if (info && info.liveStatus === 1 && typeof info.liveStartTs === 'number' && info.liveStartTs > 0) {
      uptimeTimer = setInterval(() => {
        nowTickMs.value = Date.now()
      }, UPTIME_TICK_MS)
    }
  }

  function pauseActiveVodPlayback() {
    // UXO #2 + UX1-01 Dual-Audio Guard: VOD playback MUST pause & stay suppressed while live room is active
    playerStore.setLiveActive(true)
    playerStore.playbackIntent = false
    if (playerStore.session?.playing) {
      playerStore.session = { ...playerStore.session, playing: false }
    }
    if (typeof services.player?.pause === 'function') {
      void services.player.pause().catch(() => undefined)
    }
  }

  function releasePlaySources(primaryId: string | null, allIds: string[]) {
    const merged = new Set<string>()
    if (primaryId?.trim()) merged.add(primaryId.trim())
    for (const id of allIds) {
      if (id?.trim()) merged.add(id.trim())
    }
    if (merged.size === 0) return
    if (typeof services.live?.releasePlay !== 'function') return
    const sourceIds = [...merged]
    const payload: { sourceId?: string; sourceIds: string[] } = { sourceIds }
    if (primaryId?.trim()) payload.sourceId = primaryId.trim()
    void services.live.releasePlay(payload).catch(() => undefined)
  }

  function releaseActiveSource() {
    const prevPrimary = activeSourceId
    const prevAll = activeSourceIds
    activeSourceId = null
    activeSourceIds = []
    activeStreamUrl = ''
    lines.value = []
    currentLineIndex.value = 0
    triedLineIndices.value = new Set()
    releasePlaySources(prevPrimary, prevAll)
  }

  function destroyPlayer() {
    if (livePlayer) {
      livePlayer.destroy()
      livePlayer = null
    }
  }

  function disconnectDanmaku() {
    if (liveDanmaku) {
      liveDanmaku.disconnect()
      liveDanmaku = null
    }
    danmakuStatus.value = 'disconnected'
  }

  function cleanup() {
    loadToken++
    stopUptimeTimer()
    destroyPlayer()
    disconnectDanmaku()
    releaseActiveSource()
    if (fullscreen.value && typeof services.player?.fullscreen === 'function') {
      fullscreen.value = false
      void services.player.fullscreen(false, true).catch(() => undefined)
    }
    playerStore.setLiveFullscreen(false)
    playerStore.setLiveActive(false)
  }

  function pushChatMessage(msg: LiveChatMessage) {
    if (!msg.isSelf) {
      if (blocklistStore.isUpBlocked(msg.uid)) return
      if (blocklistStore.isDanmakuBlocked({ text: msg.text, isSelf: false })) return
    }
    const next = [...messages.value, msg]
    messages.value = next.length > MAX_LIVE_CHAT_MESSAGES
      ? next.slice(next.length - MAX_LIVE_CHAT_MESSAGES)
      : next

    if (msg.kind === 'danmaku' && settingsStore.showDanmaku && danmakuEnabled.value && !paused.value) {
      latestOverlayItem.value = {
        id: msg.id,
        timeMs: 0,
        mode: 1,
        fontSize: settingsStore.settings.danmaku.fontSize,
        color: msg.color || '#ffffff',
        timestamp: msg.timestamp,
        text: msg.text,
        isSelf: Boolean(msg.isSelf),
      }
    }
  }

  function ensurePlayerAndStart(url: string) {
    activeStreamUrl = url
    if (!videoEl || !url) return
    destroyPlayer()
    livePlayer = new LiveStreamPlayer({
      video: videoEl,
      onStateChange: (next) => {
        playerState.value = next
        if (next === 'playing') streamError.value = ''
      },
      onError: (msg) => {
        streamError.value = msg
      },
    })
    videoEl.volume = volume.value
    videoEl.muted = muted.value
    paused.value = false
    void livePlayer.load(url)
  }

  async function startStream(roomId: number, qn: number | undefined, token: number) {
    const playInfo = await services.live.playInfo(roomId, qn)
    const incomingIds = collectSourceIds(playInfo)
    if (token !== loadToken) {
      releasePlaySources(playInfo.sourceId || null, incomingIds)
      return
    }

    const incomingSet = new Set(incomingIds)
    const prevPrimary = activeSourceId && !incomingSet.has(activeSourceId) ? activeSourceId : null
    const prevToRelease = activeSourceIds.filter((id) => !incomingSet.has(id))

    const resolvedLines = normalizePlayLines(playInfo)
    activeSourceId = playInfo.sourceId
    activeSourceIds = incomingIds
    lines.value = resolvedLines
    currentLineIndex.value = 0
    triedLineIndices.value = new Set([0])
    currentQn.value = playInfo.currentQn
    acceptQn.value = playInfo.acceptQn

    if (prevPrimary || prevToRelease.length > 0) {
      releasePlaySources(prevPrimary, prevToRelease)
    }

    ensurePlayerAndStart(resolvedLines[0]?.streamUrl || playInfo.streamUrl)
  }

  async function startDanmaku(roomId: number, token: number) {
    try {
      const info = await services.live.danmuInfo(roomId)
      if (token !== loadToken) return
      disconnectDanmaku()
      liveDanmaku = new LiveDanmakuClient({
        onMessage: pushChatMessage,
        onOnlineChange: (count) => {
          if (Number.isFinite(count) && count >= 0) onlineCount.value = count
        },
        onStatusChange: (next) => {
          danmakuStatus.value = next
        },
        webSocketCtor: options.webSocketCtor,
        heartbeatIntervalMs: options.heartbeatIntervalMs,
      })
      liveDanmaku.connect(info)
    } catch {
      if (token === loadToken) {
        danmakuStatus.value = 'error'
      }
    }
  }

  async function loadRoom() {
    const roomId = numericRoomId.value
    cleanup()
    pauseActiveVodPlayback()

    if (!roomId) {
      playerStore.setLiveActive(false)
      status.value = 'error'
      errorMessage.value = '无效的直播间号'
      return
    }

    const token = ++loadToken
    status.value = 'loading'
    errorMessage.value = null
    streamError.value = ''
    chatFeedback.value = ''
    messages.value = []
    latestOverlayItem.value = null
    following.value = false

    try {
      const info = await services.live.roomDetail(roomId)
      if (token !== loadToken) return
      detail.value = info
      onlineCount.value = info.online
      following.value = info.following === true
      status.value = 'ready'
      startUptimeTimerIfNeeded(info)

      if (info.liveStatus !== 1) {
        return
      }

      await Promise.all([
        startStream(info.roomId, undefined, token).catch((err) => {
          if (token === loadToken) {
            streamError.value = err instanceof Error ? err.message : '直播流加载失败，请刷新重试'
          }
        }),
        startDanmaku(info.roomId, token),
      ])
    } catch {
      if (token !== loadToken) return
      status.value = 'error'
      errorMessage.value = '无法加载直播间信息，请重试'
    }
  }

  function switchLine(index: number) {
    const list = lines.value
    if (index < 0 || index >= list.length) return
    if (index === currentLineIndex.value && !streamError.value) return
    const target = list[index]
    if (!target?.streamUrl) return
    currentLineIndex.value = index
    triedLineIndices.value = new Set(triedLineIndices.value).add(index)
    streamError.value = ''
    // Only swap video stream — NEVER disconnect LiveDanmakuClient stream
    ensurePlayerAndStart(target.streamUrl)
  }

  const actions = {
    load: loadRoom,
    attachVideo(el: HTMLVideoElement | null) {
      videoEl = el
      if (videoEl && activeStreamUrl && !livePlayer) {
        ensurePlayerAndStart(activeStreamUrl)
      }
    },
    togglePause() {
      if (!livePlayer) return
      if (paused.value) {
        paused.value = false
        void livePlayer.play()
      } else {
        paused.value = true
        livePlayer.pause()
      }
    },
    async reloadStream() {
      const roomId = detail.value?.roomId || numericRoomId.value
      if (!roomId) return
      streamError.value = ''
      if (livePlayer && activeStreamUrl) {
        paused.value = false
        await livePlayer.reload()
        return
      }
      const token = loadToken
      try {
        await startStream(roomId, currentQn.value, token)
      } catch {
        if (token === loadToken) streamError.value = '刷新直播流失败，请重试'
      }
    },
    switchLine,
    selectLine: switchLine,
    async selectQuality(qn: number) {
      const roomId = detail.value?.roomId || numericRoomId.value
      if (!roomId || qn === currentQn.value) return
      const token = loadToken
      streamError.value = ''
      try {
        await startStream(roomId, qn, token)
      } catch {
        if (token === loadToken) streamError.value = '切换画质失败，请重试'
      }
    },
    setVolume(next: number) {
      const clamped = Math.max(0, Math.min(1, next))
      volume.value = clamped
      if (clamped > 0 && muted.value) muted.value = false
      if (videoEl) {
        videoEl.volume = clamped
        videoEl.muted = muted.value
      }
    },
    toggleMute() {
      muted.value = !muted.value
      if (videoEl) videoEl.muted = muted.value
    },
    toggleDanmaku() {
      danmakuEnabled.value = !danmakuEnabled.value
    },
    async toggleFullscreen() {
      const next = !fullscreen.value
      if (typeof services.player?.fullscreen !== 'function') {
        fullscreen.value = next
        playerStore.setLiveFullscreen(next)
        return
      }
      try {
        const res = await services.player.fullscreen(next, !next)
        fullscreen.value = res.locked ? next : Boolean(res.fullscreen)
      } catch {
        fullscreen.value = next
      }
      playerStore.setLiveFullscreen(fullscreen.value)
    },
    setChatDraft(value: string) {
      chatDraft.value = value
    },
    async sendChat() {
      const roomId = detail.value?.roomId || numericRoomId.value
      const msg = chatDraft.value.trim()
      if (!roomId || !msg || sendingChat.value) return
      if (authStore.status !== 'authenticated') {
        chatFeedback.value = '请先登录后再发送弹幕'
        return
      }
      sendingChat.value = true
      chatFeedback.value = ''
      try {
        await services.live.sendDanmaku({ roomId, msg })
        chatDraft.value = ''
        pushChatMessage({
          id: `live-self-${Date.now()}-${++selfMsgSeq}`,
          kind: 'danmaku',
          uid: authStore.user?.userId ?? '0',
          uname: authStore.user?.displayName || '我',
          text: msg,
          color: '#ffffff',
          timestamp: Date.now(),
          isSelf: true,
        })
      } catch (error) {
        const appError = error instanceof AppError ? error : new AppError('UNEXPECTED_ERROR', true)
        chatFeedback.value = appError.code === 'AUTH_REQUIRED' ? '请先登录后再发送弹幕' : '发送失败，请稍后重试'
      } finally {
        sendingChat.value = false
      }
    },
    async toggleFollow() {
      const uid = detail.value?.uid
      if (!uid || followPending.value) return
      if (authStore.status !== 'authenticated') {
        navigate('/login')
        return
      }
      const prev = following.value
      following.value = !prev
      followPending.value = true
      try {
        const res = await services.catalog.interact({
          action: !prev ? 'follow' : 'unfollow',
          targetMid: uid,
        })
        if (typeof res.following === 'boolean') following.value = res.following
      } catch {
        following.value = prev
      } finally {
        followPending.value = false
      }
    },
    openAnchorSpace() {
      const uid = detail.value?.uid?.trim()
      if (!uid) return
      navigate(`/space/${encodeURIComponent(uid)}`)
    },
    goLogin() {
      navigate('/login')
    },
    cleanup,
  }

  watch(fullscreen, (next) => {
    playerStore.setLiveFullscreen(next)
  })

  watch(numericRoomId, (next, prev) => {
    if (next !== prev && next > 0) {
      void loadRoom()
    }
  })

  if (getCurrentInstance()) {
    onDeactivated(cleanup)
    onBeforeUnmount(cleanup)
  }

  const nextFallbackLine = computed<LivePlayLine | null>(() => {
    const list = lines.value
    if (list.length <= 1) return null
    const untried = list.find(
      (line) => line.index !== currentLineIndex.value && !triedLineIndices.value.has(line.index),
    )
    if (untried) return untried
    const nextIdx = (currentLineIndex.value + 1) % list.length
    return list[nextIdx] ?? null
  })

  const vm = computed<LiveRoomViewModel>(() => {
    const isLive = detail.value?.liveStatus === 1
    const activeLine = lines.value[currentLineIndex.value] ?? lines.value[0] ?? null
    return {
      roomId: numericRoomId.value,
      status: status.value,
      errorMessage: errorMessage.value,
      detail: detail.value,
      isLive,
      onlineLabel: `${formatOnline(onlineCount.value)}人气`,
      uptimeLabel: isLive ? formatLiveUptime(detail.value?.liveStartTs, nowTickMs.value) : '',
      playerState: playerState.value,
      streamError: streamError.value,
      paused: paused.value,
      muted: muted.value,
      volume: volume.value,
      fullscreen: fullscreen.value,
      enablePlayerGestures: settingsStore.enablePlayerGestures,
      currentQn: currentQn.value,
      acceptQn: acceptQn.value,
      lines: lines.value,
      currentLineIndex: currentLineIndex.value,
      currentLineLabel: activeLine?.label || '主线',
      nextFallbackLine: nextFallbackLine.value,
      showDanmakuFeature: settingsStore.showDanmaku,
      danmakuEnabled: danmakuEnabled.value,
      danmakuSettings: {
        ...settingsStore.settings.danmaku,
        enabled: settingsStore.showDanmaku && danmakuEnabled.value,
      },
      danmakuStatus: danmakuStatus.value,
      latestOverlayItem: latestOverlayItem.value,
      messages: messages.value,
      authenticated: authStore.status === 'authenticated',
      chatDraft: chatDraft.value,
      sendingChat: sendingChat.value,
      chatFeedback: chatFeedback.value,
      following: following.value,
      followPending: followPending.value,
    }
  })

  return {
    vm,
    actions,
    getActiveSocketCount: () => liveDanmaku?.activeSocketCount ?? 0,
    hasActiveTimers: () => Boolean(liveDanmaku?.hasActiveTimers || livePlayer?.hasActiveTimer || uptimeTimer !== null),
  }
}

function formatOnline(value: number): string {
  if (!Number.isFinite(value) || value < 0) return '0'
  if (value >= 100_000_000) return `${(value / 100_000_000).toFixed(1)}亿`
  if (value >= 10_000) return `${(value / 10_000).toFixed(1)}万`
  return String(Math.floor(value))
}
