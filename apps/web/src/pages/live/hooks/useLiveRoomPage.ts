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
import type { LiveChatMessage, LiveQualityOption, LiveRoomDetail } from '@/types/live'

export const MAX_LIVE_CHAT_MESSAGES = 200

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
  playerState: LiveStreamPlayerState
  streamError: string
  paused: boolean
  muted: boolean
  volume: number
  fullscreen: boolean
  currentQn: number
  acceptQn: LiveQualityOption[]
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
  const playerState = ref<LiveStreamPlayerState>('idle')
  const streamError = ref('')
  const paused = ref(false)
  const muted = ref(false)
  const volume = ref(1)
  const fullscreen = ref(false)
  const currentQn = ref(10_000)
  const acceptQn = ref<LiveQualityOption[]>([])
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
  let activeStreamUrl = ''
  let videoEl: HTMLVideoElement | null = null
  let livePlayer: LiveStreamPlayer | null = null
  let liveDanmaku: LiveDanmakuClient | null = null
  let selfMsgSeq = 0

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

  function releaseActiveSource() {
    if (!activeSourceId) return
    const sid = activeSourceId
    activeSourceId = null
    activeStreamUrl = ''
    if (typeof services.live?.releasePlay === 'function') {
      void services.live.releasePlay(sid).catch(() => undefined)
    }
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

    if (settingsStore.showDanmaku && danmakuEnabled.value && !paused.value) {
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
    if (token !== loadToken) {
      if (playInfo.sourceId && typeof services.live?.releasePlay === 'function') {
        void services.live.releasePlay(playInfo.sourceId).catch(() => undefined)
      }
      return
    }
    const previousSource = activeSourceId
    activeSourceId = playInfo.sourceId
    currentQn.value = playInfo.currentQn
    acceptQn.value = playInfo.acceptQn
    if (previousSource && previousSource !== playInfo.sourceId && typeof services.live?.releasePlay === 'function') {
      void services.live.releasePlay(previousSource).catch(() => undefined)
    }
    ensurePlayerAndStart(playInfo.streamUrl)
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

    try {
      const info = await services.live.roomDetail(roomId)
      if (token !== loadToken) return
      detail.value = info
      onlineCount.value = info.online
      status.value = 'ready'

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
      if (typeof services.player?.fullscreen !== 'function') return
      const next = !fullscreen.value
      try {
        const res = await services.player.fullscreen(next)
        fullscreen.value = Boolean(res.fullscreen)
        playerStore.setLiveFullscreen(fullscreen.value)
      } catch {
        // Ignore host fullscreen rejection
      }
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

  const vm = computed<LiveRoomViewModel>(() => ({
    roomId: numericRoomId.value,
    status: status.value,
    errorMessage: errorMessage.value,
    detail: detail.value,
    isLive: detail.value?.liveStatus === 1,
    onlineLabel: `${formatOnline(onlineCount.value)}人气`,
    playerState: playerState.value,
    streamError: streamError.value,
    paused: paused.value,
    muted: muted.value,
    volume: volume.value,
    fullscreen: fullscreen.value,
    currentQn: currentQn.value,
    acceptQn: acceptQn.value,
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
  }))

  return {
    vm,
    actions,
    getActiveSocketCount: () => liveDanmaku?.activeSocketCount ?? 0,
    hasActiveTimers: () => Boolean(liveDanmaku?.hasActiveTimers || livePlayer?.hasActiveTimer),
  }
}

function formatOnline(value: number): string {
  if (!Number.isFinite(value) || value < 0) return '0'
  if (value >= 100_000_000) return `${(value / 100_000_000).toFixed(1)}亿`
  if (value >= 10_000) return `${(value / 10_000).toFixed(1)}万`
  return String(Math.floor(value))
}
