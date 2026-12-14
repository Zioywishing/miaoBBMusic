import { computed, getCurrentInstance, isRef, onBeforeUnmount, onDeactivated, ref, watch, type Ref } from 'vue'
import { LiveDanmakuClient, type LiveDanmakuClientOptions, type LiveDanmakuStatus } from '@/playback/LiveDanmakuClient'
import {
  canPlayNativeHls,
  isMseFmp4Supported,
  LiveStreamPlayer,
  type LiveStreamErrorCode,
  type LiveStreamLoadOptions,
  type LiveStreamPlayerOptions,
  type LiveStreamPlayerState,
} from '@/playback/LiveStreamPlayer'
import type { NativeServices } from '@/services/NativeServices'
import { useAuthStore } from '@/stores/auth'
import { useBlocklistStore } from '@/stores/blocklist'
import { usePlayerStore } from '@/stores/player'
import { useSettingsStore } from '@/stores/settings'
import { AppError } from '@/types/app'
import type { DanmakuOverlayItem, DanmakuSettings } from '@/types/danmaku'
import type { LiveChatMessage, LivePlayInfo, LivePlayLine, LiveQualityOption, LiveRoomDetail, LiveRoomSummary } from '@/types/live'
import { humanizeAppError } from '@/utils/errorMessage'

export const MAX_LIVE_CHAT_MESSAGES = 200
const UPTIME_TICK_MS = 60_000
const AUTO_NOTICE_DISMISS_MS = 3_000

export interface LiveStreamPlayerLike {
  readonly state: LiveStreamPlayerState
  readonly hasActiveTimer: boolean
  load(playlistUrl: string, options?: LiveStreamLoadOptions): Promise<void>
  reload(): Promise<void>
  pause(): void
  play(): Promise<void>
  destroy(): void
}

export interface UseLiveRoomPageOptions {
  webSocketCtor?: LiveDanmakuClientOptions['webSocketCtor']
  heartbeatIntervalMs?: number
  createStreamPlayer?: (options: LiveStreamPlayerOptions) => LiveStreamPlayerLike
  mediaSourceCtor?: typeof MediaSource
  nativeStartupTimeoutMs?: number
  replaceNavigate?: (path: string) => void
}

export interface LiveFollowedDrawerModel {
  open: boolean
  status: 'idle' | 'loading' | 'ready' | 'error'
  refreshing: boolean
  loadingMore: boolean
  hasMore: boolean
  items: LiveRoomSummary[]
  errorMessage: string | null
}

export interface LiveRoomViewModel {
  roomId: number
  activeRoomId: number
  status: 'loading' | 'ready' | 'error'
  errorMessage: string | null
  detail: LiveRoomDetail | null
  isLive: boolean
  onlineLabel: string
  uptimeLabel: string
  playerState: LiveStreamPlayerState
  streamError: string
  autoSwitchNotice: string
  autoSwitching: boolean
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
  followedDrawer: LiveFollowedDrawerModel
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

function sanitizeLineLabel(rawLabel: string | undefined, idx: number): string {
  const trimmed = (rawLabel ?? '').trim()
  if (trimmed && !/(?:fmp4|hls|mse|avc|hevc|h264|h265|flv|\bts\b)/i.test(trimmed)) {
    return trimmed
  }
  if (idx === 0) return '主线'
  if (idx < 4) return `线路 ${idx + 1}`
  return `兼容线路 ${idx + 1}`
}

function normalizePlayLines(playInfo: LivePlayInfo): LivePlayLine[] {
  const fallbackKind = playInfo.streamKind ?? 'hls-fmp4'
  if (Array.isArray(playInfo.lines) && playInfo.lines.length > 0) {
    return playInfo.lines
      .filter((line) => Boolean(line?.streamUrl?.trim()))
      .map((line, idx) => ({
        index: idx,
        label: sanitizeLineLabel(line.label, idx),
        sourceId: line.sourceId?.trim() || playInfo.sourceId,
        streamUrl: line.streamUrl.trim(),
        streamKind: line.streamKind ?? fallbackKind,
        codec: line.codec?.trim() || undefined,
      }))
  }
  if (playInfo.streamUrl?.trim()) {
    return [
      {
        index: 0,
        label: '主线',
        sourceId: playInfo.sourceId,
        streamUrl: playInfo.streamUrl.trim(),
        streamKind: fallbackKind,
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
  const autoSwitchNotice = ref('')
  const autoSwitching = ref(false)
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
  const followedDrawerOpen = ref(false)
  const followedStatus = ref<'idle' | 'loading' | 'ready' | 'error'>('idle')
  const followedRefreshing = ref(false)
  const followedLoadingMore = ref(false)
  const followedHasMore = ref(false)
  const followedPage = ref(0)
  const followedItems = ref<LiveRoomSummary[]>([])
  const followedError = ref<string | null>(null)

  let loadToken = 0
  let followedToken = 0
  let activeSourceId: string | null = null
  let activeSourceIds: string[] = []
  let activeStreamUrl = ''
  let activeLoadOptions: LiveStreamLoadOptions = { streamKind: 'hls-fmp4' }
  let autoDowngraded = false
  let pendingLineSuccessNotice = ''
  let pendingDowngradeSuccessNotice = ''
  let videoEl: HTMLVideoElement | null = null
  let livePlayer: LiveStreamPlayerLike | null = null
  let liveDanmaku: LiveDanmakuClient | null = null
  let uptimeTimer: ReturnType<typeof setInterval> | null = null
  let autoNoticeTimer: ReturnType<typeof setTimeout> | null = null
  let selfMsgSeq = 0

  function stopUptimeTimer() {
    if (uptimeTimer !== null) {
      clearInterval(uptimeTimer)
      uptimeTimer = null
    }
  }

  function clearAutoNotice() {
    if (autoNoticeTimer !== null) {
      clearTimeout(autoNoticeTimer)
      autoNoticeTimer = null
    }
    autoSwitchNotice.value = ''
  }

  function setAutoNotice(text: string, persistent: boolean) {
    if (autoNoticeTimer !== null) {
      clearTimeout(autoNoticeTimer)
      autoNoticeTimer = null
    }
    autoSwitchNotice.value = text
    if (!persistent && text) {
      autoNoticeTimer = setTimeout(() => {
        autoSwitchNotice.value = ''
        autoNoticeTimer = null
      }, AUTO_NOTICE_DISMISS_MS)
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
    activeLoadOptions = { streamKind: 'hls-fmp4' }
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

  function cancelInFlightFollowedRequest() {
    followedToken++
    followedRefreshing.value = false
    followedLoadingMore.value = false
    if (followedStatus.value === 'loading') {
      followedStatus.value = followedItems.value.length > 0 ? 'ready' : 'idle'
    }
  }

  function resetFollowedDrawerState() {
    followedToken++
    followedDrawerOpen.value = false
    followedStatus.value = 'idle'
    followedRefreshing.value = false
    followedLoadingMore.value = false
    followedHasMore.value = false
    followedPage.value = 0
    followedItems.value = []
    followedError.value = null
  }

  async function requestFollowedRooms(opts: { append?: boolean; refresh?: boolean } = {}) {
    if (authStore.status !== 'authenticated') {
      resetFollowedDrawerState()
      return
    }
    if (typeof services.live?.followed !== 'function') return

    const append = Boolean(opts.append)
    const refresh = Boolean(opts.refresh)
    if (append && (followedLoadingMore.value || !followedHasMore.value || followedStatus.value === 'loading')) {
      return
    }
    if (!append && !refresh && followedStatus.value === 'loading') {
      return
    }

    const token = ++followedToken
    const nextPage = append ? Math.max(1, followedPage.value) + 1 : 1
    followedError.value = null

    if (append) {
      followedLoadingMore.value = true
    } else if (refresh && followedItems.value.length > 0) {
      followedRefreshing.value = true
    } else {
      followedStatus.value = 'loading'
      followedItems.value = []
      followedPage.value = 0
      followedHasMore.value = false
    }

    try {
      const result = await services.live.followed(nextPage)
      if (token !== followedToken || authStore.status !== 'authenticated') return
      const incoming = (result.items ?? []).filter((item) => Boolean(item) && item.roomId > 0)
      if (append) {
        const seen = new Set(followedItems.value.map((item) => item.roomId))
        const fresh = incoming.filter((item) => !seen.has(item.roomId))
        followedItems.value = [...followedItems.value, ...fresh]
      } else {
        followedItems.value = incoming
      }
      followedPage.value = result.page || nextPage
      followedHasMore.value = Boolean(result.hasMore) && incoming.length > 0
      followedStatus.value = 'ready'
      followedError.value = null
    } catch (err) {
      if (token !== followedToken) return
      const message = humanizeAppError(err, '无法加载在播关注，请稍后重试')
      followedError.value = message
      if (!append && followedItems.value.length === 0) {
        followedStatus.value = 'error'
      }
    } finally {
      if (token === followedToken) {
        followedRefreshing.value = false
        followedLoadingMore.value = false
      }
    }
  }

  function cleanup() {
    loadToken++
    followedDrawerOpen.value = false
    cancelInFlightFollowedRequest()
    stopUptimeTimer()
    clearAutoNotice()
    autoSwitching.value = false
    autoDowngraded = false
    pendingLineSuccessNotice = ''
    pendingDowngradeSuccessNotice = ''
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

  function isLineEligibleForAutoFailover(
    candidate: LivePlayLine,
    failedLine: LivePlayLine | null,
    errorCode?: LiveStreamErrorCode,
  ): boolean {
    if (candidate.streamKind === 'flv') return false
    if (candidate.streamKind === 'hls-ts' && videoEl && !canPlayNativeHls(videoEl)) {
      return false
    }
    if (
      errorCode === 'LIVE_FORMAT_UNSUPPORTED'
      && failedLine
      && candidate.streamKind === failedLine.streamKind
      && (candidate.codec ?? '') === (failedLine.codec ?? '')
    ) {
      return false
    }
    const isHevc = Boolean(candidate.codec && /(?:hevc|h265|hvc)/i.test(candidate.codec))
    if (
      isHevc
      && candidate.streamKind === 'hls-fmp4'
      && (options.mediaSourceCtor || typeof MediaSource !== 'undefined')
      && !isMseFmp4Supported(candidate.codec, options.mediaSourceCtor)
      && !canPlayNativeHls(videoEl)
    ) {
      return false
    }
    return true
  }

  function finishWithTerminalStreamError(
    caught: unknown,
    fallback = '直播流暂时中断，请尝试切换画质或刷新',
  ) {
    autoSwitching.value = false
    clearAutoNotice()
    pendingLineSuccessNotice = ''
    pendingDowngradeSuccessNotice = ''
    playerState.value = 'error'
    streamError.value = humanizeAppError(caught, fallback)
  }

  function handleStreamError(message: string, code: LiveStreamErrorCode | undefined, token: number) {
    if (token !== loadToken) return
    if (paused.value || detail.value?.liveStatus !== 1) {
      finishWithTerminalStreamError(code ? { code, message } : message)
      return
    }

    const failedIdx = currentLineIndex.value
    const failedLine = lines.value[failedIdx] ?? null
    const nextTried = new Set(triedLineIndices.value)
    nextTried.add(failedIdx)
    triedLineIndices.value = nextTried

    // Tier 1: silent same-quality failover to next compatible untried CDN line (NEVER disconnects danmaku)
    const nextLine = lines.value.find(
      (line) => !nextTried.has(line.index) && isLineEligibleForAutoFailover(line, failedLine, code),
    )
    if (nextLine) {
      streamError.value = ''
      playerState.value = 'buffering'
      autoSwitching.value = true
      pendingLineSuccessNotice = `已自动切换至${nextLine.label}`
      setAutoNotice(`正在切换至${nextLine.label}…`, true)
      currentLineIndex.value = nextLine.index
      triedLineIndices.value = new Set(nextTried).add(nextLine.index)
      ensurePlayerAndStart(nextLine.streamUrl, {
        streamKind: nextLine.streamKind,
        codec: nextLine.codec,
      }, token)
      return
    }

    // Tier 2: at most 1 automatic quality downgrade (NEVER overwrites preferredLiveQuality!)
    const roomId = detail.value?.roomId || numericRoomId.value
    const hasAnyHlsSupport =
      isMseFmp4Supported('avc', options.mediaSourceCtor) || canPlayNativeHls(videoEl)
    if (!autoDowngraded && roomId && !(code === 'LIVE_FORMAT_UNSUPPORTED' && !hasAnyHlsSupport)) {
      const lowerOptions = [...acceptQn.value]
        .filter((opt) => opt.qn > 0 && opt.qn < currentQn.value)
        .sort((a, b) => b.qn - a.qn)
      const nextLower = lowerOptions[0] ?? null
      if (nextLower) {
        autoDowngraded = true
        streamError.value = ''
        playerState.value = 'buffering'
        autoSwitching.value = true
        pendingLineSuccessNotice = ''
        pendingDowngradeSuccessNotice = `已自动切换至${nextLower.label}画质`
        setAutoNotice(`当前线路波动，正在切换至${nextLower.label}画质…`, true)
        triedLineIndices.value = new Set()
        void startStream(roomId, nextLower.qn, token).catch((err) => {
          if (token !== loadToken) return
          finishWithTerminalStreamError(err)
        })
        return
      }
    }

    // Tier 3: all lines & downgrade exhausted -> show clean humanized Chinese error overlay
    finishWithTerminalStreamError(code ? { code, message } : message)
  }

  function ensurePlayerAndStart(
    url: string,
    loadOpts: LiveStreamLoadOptions = { streamKind: 'hls-fmp4' },
    token = loadToken,
  ) {
    activeStreamUrl = url
    activeLoadOptions = {
      streamKind: loadOpts.streamKind ?? 'hls-fmp4',
      codec: loadOpts.codec,
    }
    if (!videoEl || !url) return
    destroyPlayer()
    const playerOpts: LiveStreamPlayerOptions = {
      video: videoEl,
      mediaSourceCtor: options.mediaSourceCtor,
      nativeStartupTimeoutMs: options.nativeStartupTimeoutMs,
      onStateChange: (next) => {
        if (token !== loadToken) return
        playerState.value = next
        if (next === 'playing') {
          streamError.value = ''
          if (autoSwitching.value) {
            autoSwitching.value = false
            const confirmMsg =
              pendingDowngradeSuccessNotice
              || pendingLineSuccessNotice
              || '已自动切换至流畅线路'
            pendingDowngradeSuccessNotice = ''
            pendingLineSuccessNotice = ''
            setAutoNotice(confirmMsg, false)
          }
        }
      },
      onError: (msg, code) => {
        handleStreamError(msg, code, token)
      },
    }
    livePlayer = options.createStreamPlayer
      ? options.createStreamPlayer(playerOpts)
      : new LiveStreamPlayer(playerOpts)
    videoEl.volume = volume.value
    videoEl.muted = muted.value
    paused.value = false
    void livePlayer.load(url, activeLoadOptions).catch((err) => {
      if (token === loadToken) {
        finishWithTerminalStreamError(err)
      }
    })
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

    const firstLine = resolvedLines[0]
    ensurePlayerAndStart(
      firstLine?.streamUrl || playInfo.streamUrl,
      {
        streamKind: firstLine?.streamKind ?? playInfo.streamKind ?? 'hls-fmp4',
        codec: firstLine?.codec,
      },
      token,
    )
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

      const preferredQn = settingsStore.preferredLiveQuality
      const initialQn = preferredQn > 0 ? preferredQn : undefined

      await Promise.all([
        startStream(info.roomId, initialQn, token).catch((err) => {
          if (token === loadToken) {
            finishWithTerminalStreamError(err)
          }
        }),
        startDanmaku(info.roomId, token),
      ])
    } catch (err) {
      if (token !== loadToken) return
      status.value = 'error'
      errorMessage.value = humanizeAppError(err, '无法加载直播间信息，请重试')
    }
  }

  function switchLine(index: number) {
    const list = lines.value
    if (index < 0 || index >= list.length) return
    if (index === currentLineIndex.value && !streamError.value) return
    const target = list[index]
    if (!target?.streamUrl) return
    autoSwitching.value = false
    clearAutoNotice()
    pendingLineSuccessNotice = ''
    pendingDowngradeSuccessNotice = ''
    currentLineIndex.value = index
    triedLineIndices.value = new Set([index])
    streamError.value = ''
    // Only swap video stream — NEVER disconnect LiveDanmakuClient stream
    ensurePlayerAndStart(target.streamUrl, {
      streamKind: target.streamKind,
      codec: target.codec,
    })
  }

  async function selectQuality(qn: number) {
    const roomId = detail.value?.roomId || numericRoomId.value
    if (!roomId || (qn === currentQn.value && !streamError.value)) return
    const token = loadToken
    streamError.value = ''
    autoDowngraded = false
    autoSwitching.value = false
    clearAutoNotice()
    pendingLineSuccessNotice = ''
    pendingDowngradeSuccessNotice = ''
    triedLineIndices.value = new Set()

    // Persist explicit user live quality preference (Tier 2 auto-downgrade NEVER calls this)
    settingsStore.patch({ preferredLiveQuality: qn })
    if (typeof services.settings?.update === 'function') {
      void services.settings.update({ preferredLiveQuality: qn }).catch(() => undefined)
    }

    playerState.value = 'loading'
    try {
      await startStream(roomId, qn, token)
    } catch (err) {
      if (token === loadToken) {
        destroyPlayer()
        finishWithTerminalStreamError(err, '切换画质失败，请重试')
      }
    }
  }

  const actions = {
    load: loadRoom,
    attachVideo(el: HTMLVideoElement | null) {
      videoEl = el
      if (videoEl && activeStreamUrl && !livePlayer) {
        ensurePlayerAndStart(activeStreamUrl, activeLoadOptions)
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
      autoDowngraded = false
      autoSwitching.value = false
      clearAutoNotice()
      pendingLineSuccessNotice = ''
      pendingDowngradeSuccessNotice = ''
      triedLineIndices.value = new Set([currentLineIndex.value])
      const token = loadToken
      playerState.value = 'loading'
      if (livePlayer && activeStreamUrl) {
        paused.value = false
        try {
          await livePlayer.reload()
        } catch (err) {
          if (token === loadToken) {
            finishWithTerminalStreamError(err, '刷新直播流失败，请重试')
          }
        }
        return
      }
      try {
        await startStream(roomId, currentQn.value, token)
      } catch (err) {
        if (token === loadToken) {
          destroyPlayer()
          finishWithTerminalStreamError(err, '刷新直播流失败，请重试')
        }
      }
    },
    switchLine,
    selectLine: switchLine,
    selectQuality,
    switchQuality: selectQuality,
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
        chatFeedback.value = appError.code === 'AUTH_REQUIRED'
          ? '请先登录后再发送弹幕'
          : humanizeAppError(error, '发送失败，请稍后重试')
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
    openFollowedDrawer() {
      if (authStore.status !== 'authenticated' || fullscreen.value) return
      followedDrawerOpen.value = true
      if (followedStatus.value === 'idle' || followedStatus.value === 'error') {
        void requestFollowedRooms()
      }
    },
    closeFollowedDrawer() {
      followedDrawerOpen.value = false
    },
    refreshFollowedDrawer() {
      if (authStore.status !== 'authenticated') return
      void requestFollowedRooms({ refresh: true })
    },
    loadMoreFollowedRooms() {
      if (authStore.status !== 'authenticated') return
      void requestFollowedRooms({ append: true })
    },
    switchFollowedRoom(targetRoomId: number) {
      if (!Number.isSafeInteger(targetRoomId) || targetRoomId <= 0) return
      followedDrawerOpen.value = false
      const currentCanonical = detail.value?.roomId || numericRoomId.value
      const currentShort = detail.value?.shortId || 0
      if (
        targetRoomId === numericRoomId.value
        || targetRoomId === currentCanonical
        || (currentShort > 0 && targetRoomId === currentShort)
      ) {
        return
      }
      const go = options.replaceNavigate ?? navigate
      go(`/live/${targetRoomId}`)
    },
    goLogin() {
      navigate('/login')
    },
    cleanup,
  }

  watch(fullscreen, (next) => {
    if (next) {
      followedDrawerOpen.value = false
    }
    playerStore.setLiveFullscreen(next)
  })

  watch(
    () => authStore.status,
    (next) => {
      if (next !== 'authenticated') {
        resetFollowedDrawerState()
      }
    },
  )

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
    const authenticated = authStore.status === 'authenticated'
    const activeRoomId = detail.value?.roomId || numericRoomId.value
    const visibleFollowedItems = authenticated
      ? followedItems.value.filter(
          (item) => !blocklistStore.isUpBlocked(item.uid) && !blocklistStore.isTextBlocked(item.title),
        )
      : []
    return {
      roomId: numericRoomId.value,
      activeRoomId,
      status: status.value,
      errorMessage: errorMessage.value,
      detail: detail.value,
      isLive,
      onlineLabel: `${formatOnline(onlineCount.value)}人气`,
      uptimeLabel: isLive ? formatLiveUptime(detail.value?.liveStartTs, nowTickMs.value) : '',
      playerState: playerState.value,
      streamError: streamError.value,
      autoSwitchNotice: autoSwitchNotice.value,
      autoSwitching: autoSwitching.value,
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
      authenticated,
      chatDraft: chatDraft.value,
      sendingChat: sendingChat.value,
      chatFeedback: chatFeedback.value,
      following: following.value,
      followPending: followPending.value,
      followedDrawer: {
        open: authenticated && !fullscreen.value && followedDrawerOpen.value,
        status: authenticated ? followedStatus.value : 'idle',
        refreshing: authenticated && followedRefreshing.value,
        loadingMore: authenticated && followedLoadingMore.value,
        hasMore: authenticated && followedHasMore.value,
        items: visibleFollowedItems,
        errorMessage: authenticated ? followedError.value : null,
      },
    }
  })

  return {
    vm,
    actions,
    getActiveSocketCount: () => liveDanmaku?.activeSocketCount ?? 0,
    hasActiveTimers: () =>
      Boolean(
        liveDanmaku?.hasActiveTimers
        || livePlayer?.hasActiveTimer
        || uptimeTimer !== null
        || autoNoticeTimer !== null,
      ),
  }
}

function formatOnline(value: number): string {
  if (!Number.isFinite(value) || value < 0) return '0'
  if (value >= 100_000_000) return `${(value / 100_000_000).toFixed(1)}亿`
  if (value >= 10_000) return `${(value / 10_000).toFixed(1)}万`
  return String(Math.floor(value))
}
