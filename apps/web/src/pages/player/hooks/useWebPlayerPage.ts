import { computed, onMounted, onUnmounted, ref, watch, watchEffect } from 'vue'
import type { NativeServices } from '@/services/NativeServices'
import type {
  ProcessingGraphEdge,
  ProcessingNodeSelection,
  WebPlayerSnapshot,
} from '@contracts/player'
import { openTextFile, saveTextFile } from '@/hybrid/FileTransfer'
import { saveBinaryFile } from '@/hybrid/FileTransfer'
import type { MobileMediaCommand } from '@/hybrid/MobileHost'
import type { VideoAspectRatio } from '@/components/media/WebVideoSurface.vue'
import { useSleepTimerController } from '@/pages/player/hooks/useSleepTimerController'
import type { AutoNextTarget } from '@/pages/player/types'
import type { OfflineDownloadMode, OfflineDownloadRecord } from '@/types/downloads'
import { humanizeAppError } from '@/utils/errorMessage'
import { useAppStore } from '@/stores/app'
import { useAuthStore } from '@/stores/auth'
import { useDownloadsStore } from '@/stores/downloads'
import { useBlocklistStore } from '@/stores/blocklist'
import { useHistoryStore } from '@/stores/history'
import { usePlayerStore } from '@/stores/player'
import { useQueueStore } from '@/stores/queue'
import { useSettingsStore } from '@/stores/settings'
import { useSleepTimerStore, type SleepTimerPreset } from '@/stores/sleepTimer'
import { findActiveCueIndex, pickPreferredTrack, useSubtitlesStore } from '@/stores/subtitles'
import {
  AppError,
  type PreferredAudioQuality,
  type PreferredVideoQuality,
  type VideoCardModel,
  type VideoPartModel,
  type VideoSeason,
  type VideoSeasonEpisode, type VideoShotData,
} from '@/types/app'
import type { PracticeBookmark } from '@/types/bookmarks'
import type { DanmakuMode, DanmakuOverlayItem, DanmakuSettings } from '@/types/danmaku'
import type { PlayMode, QueueItem } from '@/types/queue'
import type { SubtitleCue, SubtitleTrack, VideoChapter } from '@/types/subtitles'
import {
  formatCuesToLrc,
  MAX_SUBTITLE_FILE_BYTES,
  parseSubtitleFile,
  SubtitleParseError,
} from '@/utils/subtitleFormat'

export const PLAYBACK_RATES = [0.5, 0.6, 0.75, 0.8, 0.9, 1, 1.25, 1.5, 2] as const

export function audioQualityRank(quality: number): number {
  switch (quality) {
    case 30216: return 10
    case 30232: return 20
    case 30280: return 30
    case 30251: return 40
    default: return quality
  }
}

const PREFERRED_VIDEO_QN: Record<PreferredVideoQuality, number> = {
  auto: 80,
  '2160p': 120,
  '1080p60': 116,
  '1080p': 80,
  '720p': 64,
  '480p': 32,
}

const PREFERRED_AUDIO_ID: Record<PreferredAudioQuality, number | undefined> = {
  auto: undefined,
  flac: 30251,
  high: 30280,
  standard: 30232,
}

const LOOP_MIN_SPAN_MS = 500
const AUTO_NEXT_SECONDS = 3
const HISTORY_SAVE_INTERVAL_MS = 15_000
const CLOUD_HEARTBEAT_INTERVAL_MS = 15_000
const HUD_TOAST_DURATION_MS = 1400

const PLAY_MODE_TOAST: Record<PlayMode, string> = {
  order: '顺序播放',
  loop: '列表循环',
  single: '单曲循环',
  shuffle: '随机播放',
}

export function findAdjacentSeasonEpisode(
  season: VideoSeason | null | undefined,
  currentVideoId: string,
  delta: -1 | 1,
): VideoSeasonEpisode | null {
  if (!season || !currentVideoId) return null
  // PGC seasons keep auto-next / prev strictly within the active section so main episodes never jump into trailers/PVs.
  for (const section of season.sections) {
    const sectionIdx = section.episodes.findIndex((ep) => ep.videoId === currentVideoId)
    if (sectionIdx >= 0) {
      const currentEp = section.episodes[sectionIdx]!
      const isPgcSection =
        Boolean(currentEp.isPgc)
        || /^ep\d+$/i.test(currentVideoId)
        || section.episodes.some((ep) => Boolean(ep.isPgc))
      if (isPgcSection) {
        return section.episodes[sectionIdx + delta] ?? null
      }
      break
    }
  }
  const flat = season.sections.flatMap((section) => section.episodes)
  const idx = flat.findIndex((ep) => ep.videoId === currentVideoId)
  if (idx < 0) return null
  return flat[idx + delta] ?? null
}

export const MAX_BATCH_DOWNLOAD = 30
export const BATCH_DOWNLOAD_STEP_DELAY_MS = 120

export interface BatchDownloadCandidate {
  key: string
  videoId: string
  partId: string
  title: string
  partTitle?: string
  displayTitle: string
  coverUrl?: string
  durationMs: number
  isCurrent: boolean
  status: 'none' | 'completed' | 'active' | 'failed'
}

export interface BatchDownloadSelectionItem {
  videoId: string
  partId: string
  title: string
  partTitle?: string
  coverUrl?: string
  durationMs: number
}

export interface BatchDownloadResultSummary {
  requested: number
  succeeded: number
  failed: number
  quotaExceeded: number
  message: string
}

function toDownloadCandidateStatus(record: OfflineDownloadRecord | null | undefined): BatchDownloadCandidate['status'] {
  if (!record) return 'none'
  if (record.status === 'completed') return 'completed'
  if (record.status === 'queued' || record.status === 'downloading' || record.status === 'paused') {
    return 'active'
  }
  return 'failed'
}

function isQuotaExceededError(caught: unknown): boolean {
  const chunks: string[] = []
  if (caught instanceof AppError) {
    chunks.push(caught.code, caught.message)
  } else if (caught instanceof Error) {
    chunks.push(caught.message)
  } else if (typeof caught === 'string') {
    chunks.push(caught)
  }
  const lowered = chunks.join(' ').toLowerCase()
  return (
    lowered.includes('quota')
    || lowered.includes('配额')
    || lowered.includes('存储空间不足')
    || lowered.includes('空间不足')
  )
}

export function buildBatchDownloadCandidates(input: {
  session: { videoId: string; partId: string; title: string } | null | undefined
  parts: readonly VideoPartModel[]
  season: VideoSeason | null | undefined
  posterUrl?: string
  findDownload: (videoId: string, partId?: string | null) => OfflineDownloadRecord | null
}): BatchDownloadCandidate[] {
  const { session, parts, season, posterUrl = '', findDownload } = input
  if (!session) return []

  // Priority 1: Multi-P video (parts.length > 1)
  if (parts.length > 1) {
    return parts.map((part, index) => {
      const prefix = `P${index + 1}`
      const rawLabel = part.label.trim()
      const displayTitle = rawLabel
        ? (rawLabel.toUpperCase().startsWith(prefix) ? rawLabel : `${prefix} · ${rawLabel}`)
        : prefix
      const record = findDownload(session.videoId, part.partId)
      return {
        key: `${session.videoId}::${part.partId}`,
        videoId: session.videoId,
        partId: part.partId,
        title: session.title,
        partTitle: rawLabel || prefix,
        displayTitle,
        coverUrl: posterUrl || undefined,
        durationMs: part.durationMs,
        isCurrent: part.partId === session.partId,
        status: toDownloadCandidateStatus(record),
      }
    })
  }

  // Priority 2: UGC 合集 or PGC 剧集 (seasonEpisodes.length > 1)
  if (season && season.sections.length > 0) {
    let episodes: VideoSeasonEpisode[] = []
    const isPgcSeason =
      /^epd+$/i.test(session.videoId)
      || season.sections.some((section) => section.episodes.some((ep) => Boolean(ep.isPgc)))

    if (isPgcSeason) {
      const activeSection = season.sections.find((section) =>
        section.episodes.some((ep) => ep.videoId === session.videoId),
      )
      if (activeSection && activeSection.episodes.length > 1) {
        episodes = activeSection.episodes
      }
    }
    if (episodes.length <= 1) {
      episodes = season.sections.flatMap((section) => section.episodes)
    }

    const seen = new Set<string>()
    const deduped: VideoSeasonEpisode[] = []
    for (const ep of episodes) {
      const key = `${ep.videoId}::${ep.partId || ''}`
      if (seen.has(key)) continue
      seen.add(key)
      deduped.push(ep)
    }

    if (deduped.length > 1) {
      return deduped.map((ep, index) => {
        const key = `${ep.videoId}::${ep.partId || ''}`
        const title = ep.title.trim() || `第 ${index + 1} 集`
        const record = findDownload(ep.videoId, ep.partId || undefined)
        return {
          key,
          videoId: ep.videoId,
          partId: ep.partId || '',
          title,
          partTitle: title,
          displayTitle: title,
          coverUrl: ep.coverId || posterUrl || undefined,
          durationMs: ep.durationMs,
          isCurrent:
            ep.videoId === session.videoId
            && (!ep.partId || !session.partId || ep.partId === session.partId),
          status: toDownloadCandidateStatus(record),
        }
      })
    }
  }

  // Single-P with no multi-episode season -> strictly empty (0 batch UI!)
  return []
}

export interface UseWebPlayerPageOptions {
  posterUrl?: () => string
  parts?: () => VideoPartModel[]
  season?: () => VideoSeason | null
  nextRelated?: () => VideoCardModel | null
  isBackground?: () => boolean
  onSelectPart?: (partId: string) => void | Promise<void>
  onRememberMedia?: (item: { videoId: string; title: string; authorName: string; coverId: string }) => void
  onNavigateVideo?: (videoId: string, options?: { partId?: string; keepFullscreen?: boolean }) => void
}

function extractErrorDiagnostic(error: unknown): string {
  // arch-allow-raw-error: internal classifier string (never rendered directly to UI)
  if (error instanceof AppError) return `${error.code} ${error.message}`
  if (error instanceof Error) return error.message
  return String(error ?? '')
}

function mapDanmakuSendError(error: unknown): string {
  const code = error instanceof AppError ? error.code : extractErrorDiagnostic(error)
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
  const appStore = useAppStore()
  const authStore = useAuthStore()
  const downloadsStore = useDownloadsStore()
  const store = usePlayerStore()
  const settingsStore = useSettingsStore()
  const queueStore = useQueueStore()
  const historyStore = useHistoryStore()
  const sleepTimerStore = useSleepTimerStore()
  const subtitlesStore = useSubtitlesStore()
  const blocklistStore = useBlocklistStore()

  const snapshot = ref<WebPlayerSnapshot>()
  const volume = ref(1)
  const rate = ref(1)
  const boostActive = ref(false)
  let savedRateBeforeBoost: number | null = null
  const aspectRatio = ref<VideoAspectRatio>('fit')
  const mirrorHorizontal = ref(false)
  const downloadPending = ref(false)
  const downloadFeedback = ref('')
  let lastCloudHeartbeatAt = 0
  let lastCloudHeartbeatSec = -1
  let lastCloudHeartbeatKey = ''
  let lastKnownPositionMs = 0
  const videoshot = ref<VideoShotData | null>(null)
  const videoshotCache = new Map<string, VideoShotData>()
  let videoshotToken = 0
  const message = ref('')
  const opening = ref(false)
  const wanted = ref(store.playbackIntent)
  const selection = ref<{ videoQualities: number[]; audioQualities: number[]; audioQuality: number }>()
  const nodes = ref<ProcessingNodeSelection[]>([])
  const edges = ref<ProcessingGraphEdge[] | null>(null)
  const pluginNamesById = ref<Record<string, string>>({})
  let flacFallbackNotified = false

  // Danmaku state
  const danmakuItems = ref<DanmakuOverlayItem[]>([])
  const visibleDanmakuItems = computed(() =>
    danmakuItems.value.filter((item) => !blocklistStore.isDanmakuBlocked(item)),
  )
  const danmakuSettings = computed(() => settingsStore.settings.danmaku)
  const latestSentDanmaku = ref<DanmakuOverlayItem | null>(null)
  const sentDanmakuCount = ref(0)
  const danmakuSending = ref(false)
  const danmakuError = ref('')
  const danmakuRestoreDraft = ref<{ token: number; text: string } | null>(null)
  let danmakuRequestId = 0

  // A-B Practice Loop & Bookmarks state
  const loopA = ref<number | null>(null)
  const loopB = ref<number | null>(null)
  const loopCount = ref(0)
  let loopTriggeredEpoch = -1
  const bookmarks = ref<PracticeBookmark[]>([])
  const bookmarksLoading = ref(false)
  const bookmarkSaving = ref(false)
  const bookmarkError = ref('')
  let bookmarkRequestId = 0

  // Subtitles local display toggle, local lyrics & video chapters request guards
  const subtitlesActive = ref(true)
  const localLyricsError = ref('')
  let subtitleListToken = 0
  let subtitleCuesToken = 0
  let subtitleSecondaryCuesToken = 0
  let chaptersToken = 0
  let lastReconnectCount = 0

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

  function clearHudToast() {
    clearTimeout(hudToastTimer)
    hudToastTimer = undefined
    hudToast.value = null
  }

  function showHudToast(text: string, durationMs = HUD_TOAST_DURATION_MS) {
    hudToast.value = text
    clearTimeout(hudToastTimer)
    hudToastTimer = setTimeout(() => {
      hudToast.value = null
      hudToastTimer = undefined
    }, durationMs)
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

  const systemMedia = typeof navigator !== 'undefined' && 'mediaSession' in navigator ? navigator.mediaSession : undefined
  let systemAnchor: { position: number; rate: number; time: number; state: string; epoch: number } | undefined
  let lastMediaKeyAt = -Infinity
  let lastMediaKeyGroup = ''
  let unsubscribeEvents: (() => void) | undefined
  let mediaKeysRegistered = false

  function syncSystemMediaMetadata() {
    if (!systemMedia || typeof MediaMetadata === 'undefined') return
    const session = store.session
    if (!session) {
      systemMedia.metadata = null
      return
    }
    const poster =
      options.posterUrl?.() ||
      (store.videoContext?.videoId === session.videoId ? store.videoContext.posterUrl : '') ||
      ''
    systemMedia.metadata = new MediaMetadata({
      title: session.title,
      artist: session.authorName,
      album: 'MiaoBili',
      artwork: poster ? [{ src: poster }] : [],
    })
  }

  function syncDesktopMediaKeys(active: boolean) {
    if (active === mediaKeysRegistered) return
    mediaKeysRegistered = active
    if (typeof services.window?.setMediaKeysActive === 'function') {
      void services.window.setMediaKeysActive(active).catch(() => {})
    }
  }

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

  function currentSeason(): VideoSeason | null {
    if (options.season) return options.season() ?? null
    const videoId = store.session?.videoId
    if (!videoId || store.videoContext?.videoId !== videoId) return null
    return store.videoContext.season ?? store.videoContext.detail?.season ?? null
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

  function isSnapshotOffline(): boolean {
    const raw = snapshot.value as
      | (WebPlayerSnapshot & { offline?: boolean; streamInfo?: { offline?: boolean } | null })
      | undefined
    return Boolean(raw?.offline || raw?.streamInfo?.offline)
  }

  function isSnapshotAudioOnly(): boolean {
    const raw = snapshot.value as
      | (WebPlayerSnapshot & { audioOnly?: boolean; streamInfo?: { audioOnly?: boolean } | null })
      | undefined
    return Boolean(raw?.audioOnly || raw?.streamInfo?.audioOnly)
  }

  function parseNumericCid(partId?: string | null): number {
    const raw = (partId ?? '').trim()
    if (!raw) return 0
    if (/^\d+$/.test(raw)) return Number.parseInt(raw, 10)
    const match = raw.match(/(\d+)(?!.*\d)/)
    return match ? Number.parseInt(match[1]!, 10) : 0
  }

  function reportCloudProgress(
    force = false,
    ended = false,
    explicitPositionMs?: number,
    overrideTarget?: { videoId: string; partId: string; aid?: number | null },
  ) {
    if (!settingsStore.syncCloudHistory) return
    if (authStore.status !== 'authenticated') return
    if (typeof services.history?.reportProgress !== 'function') return
    if (!overrideTarget && isSnapshotOffline()) return
    const targetVideoId = overrideTarget?.videoId ?? store.session?.videoId ?? lastSessionMeta?.videoId ?? ''
    const targetPartId = overrideTarget?.partId ?? store.session?.partId ?? lastSessionMeta?.partId ?? ''
    if (!targetVideoId) return

    const posMs = Math.max(0, Math.round(explicitPositionMs ?? currentPositionMs()))
    const playedTimeSec = Math.max(0, Math.floor(posMs / 1000))
    if (!ended && playedTimeSec <= 0 && !force) return

    const now = Date.now()
    const key = `${targetVideoId}::${targetPartId}`
    if (!force && !ended) {
      if (now - lastCloudHeartbeatAt < CLOUD_HEARTBEAT_INTERVAL_MS) return
      if (key === lastCloudHeartbeatKey && playedTimeSec === lastCloudHeartbeatSec) return
    }
    if (force && !ended && key === lastCloudHeartbeatKey && playedTimeSec === lastCloudHeartbeatSec) {
      return
    }

    lastCloudHeartbeatAt = now
    lastCloudHeartbeatSec = playedTimeSec
    lastCloudHeartbeatKey = key

    const aid =
      overrideTarget?.aid ??
      (store.videoContext?.videoId === targetVideoId ? store.videoContext.detail?.aid ?? undefined : undefined)

    void services.history
      .reportProgress({
        videoId: targetVideoId,
        ...(typeof aid === 'number' && Number.isFinite(aid) && aid > 0 ? { aid } : {}),
        cid: parseNumericCid(targetPartId),
        playedTimeSec,
        ...(ended ? { ended: true } : {}),
      })
      .catch(() => undefined)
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
    if (!settingsStore.showDanmaku || !partId || !services.danmaku?.list) {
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

  async function loadSubtitleCues(track: SubtitleTrack, cidHint?: string | number) {
    const cached = subtitlesStore.cuesCache[track.subtitleUrl]
    if (cached) {
      subtitlesStore.setCues(track.subtitleUrl, cached)
      return
    }
    if (typeof services.subtitles?.load !== 'function') return
    const token = ++subtitleCuesToken
    subtitlesStore.beginCues()
    try {
      const res = await services.subtitles.load({
        url: track.subtitleUrl,
        cid: cidHint ?? subtitlesStore.cid,
        trackId: track.id,
      })
      if (!mounted || token !== subtitleCuesToken) return
      subtitlesStore.setCues(track.subtitleUrl, res.cues)
    } catch {
      if (mounted && token === subtitleCuesToken) {
        subtitlesStore.failCues('字幕加载失败，请稍后重试')
      }
    }
  }

  async function loadSecondarySubtitleCues(track: SubtitleTrack, cidHint?: string | number) {
    const cached = subtitlesStore.cuesCache[track.subtitleUrl]
    if (cached) {
      subtitlesStore.completeSecondaryCues(track.subtitleUrl, cached)
      return
    }
    if (typeof services.subtitles?.load !== 'function') return
    const token = ++subtitleSecondaryCuesToken
    try {
      const res = await services.subtitles.load({
        url: track.subtitleUrl,
        cid: cidHint ?? subtitlesStore.cid,
        trackId: track.id,
      })
      if (!mounted || token !== subtitleSecondaryCuesToken) return
      subtitlesStore.completeSecondaryCues(track.subtitleUrl, res.cues)
    } catch {
      if (mounted && token === subtitleSecondaryCuesToken) {
        subtitlesStore.failSecondaryCues()
      }
    }
  }

  async function loadChapters() {
    const session = store.session
    if (!settingsStore.showVideoChapters || !session) {
      chaptersToken++
      subtitlesStore.clearChapters()
      return
    }
    const cidKey = session.partId
    if (!cidKey || typeof services.catalog?.chapters !== 'function') return
    if (subtitlesStore.chaptersCid === cidKey && subtitlesStore.chaptersStatus === 'ready') {
      return
    }
    const token = ++chaptersToken
    subtitlesStore.beginChapters(cidKey)
    try {
      const res = await services.catalog.chapters({
        videoId: session.videoId,
        cid: cidKey,
        partId: cidKey,
        aid: store.videoContext?.detail?.aid ?? undefined,
      })
      if (!mounted || token !== chaptersToken || store.session?.partId !== cidKey) return
      subtitlesStore.setChapters(cidKey, res.chapters ?? [])
    } catch {
      if (mounted && token === chaptersToken) {
        subtitlesStore.setChapters(cidKey, [])
      }
    }
  }

  async function loadSubtitles() {
    const session = store.session
    localLyricsError.value = ''
    if (!settingsStore.showSubtitles || !session || typeof services.subtitles?.list !== 'function') {
      subtitleListToken++
      subtitleCuesToken++
      subtitleSecondaryCuesToken++
      subtitlesStore.reset()
      return
    }
    const token = ++subtitleListToken
    subtitleCuesToken++
    subtitleSecondaryCuesToken++
    subtitlesStore.setPreference(
      subtitlesActive.value,
      settingsStore.settings.subtitlePreferredLan,
    )
    subtitlesStore.beginTracks(session.partId)

    const localPromise =
      typeof services.subtitles?.getLocal === 'function'
        ? services.subtitles
            .getLocal({ videoId: session.videoId, partId: session.partId || undefined })
            .catch(() => null)
        : Promise.resolve(null)

    try {
      const [result, localEntry] = await Promise.all([
        services.subtitles.list({
          videoId: session.videoId,
          partId: session.partId,
          aid: store.videoContext?.detail?.aid ?? undefined,
        }),
        localPromise,
      ])
      if (!mounted || token !== subtitleListToken || store.session?.partId !== session.partId) return
      if (localEntry) {
        subtitlesStore.setLocalLyrics(localEntry)
      }
      const chosen = subtitlesStore.setTracks(
        String(result.cid || session.partId),
        result.tracks,
        result.needLogin,
      )
      // Shared player/wbi/v2 hydration: when both switches are ON, consume chapters with 0 extra video.chapters RPC!
      if (settingsStore.showVideoChapters && Array.isArray(result.chapters)) {
        chaptersToken++
        subtitlesStore.setChapters(session.partId, result.chapters)
      }
      if (chosen) {
        void loadSubtitleCues(chosen, result.cid || session.partId)
      }
    } catch {
      if (!mounted || token !== subtitleListToken || store.session?.partId !== session.partId) return
      const localEntry = await localPromise
      if (!mounted || token !== subtitleListToken || store.session?.partId !== session.partId) return
      if (localEntry) {
        subtitlesStore.setLocalLyrics(localEntry, { activate: true })
        return
      }
      subtitlesStore.failTracks('字幕列表加载失败，请稍后重试')
    }
  }

  async function loadBookmarks() {
    const session = store.session
    const reqId = ++bookmarkRequestId
    bookmarkError.value = ''
    if (!session || typeof services.bookmarks?.list !== 'function') {
      bookmarks.value = []
      bookmarksLoading.value = false
      return
    }
    bookmarksLoading.value = true
    try {
      const items = await services.bookmarks.list({
        videoId: session.videoId,
        partId: session.partId,
      })
      if (mounted && reqId === bookmarkRequestId) {
        bookmarks.value = items
      }
    } catch {
      if (mounted && reqId === bookmarkRequestId) {
        bookmarks.value = []
      }
    } finally {
      if (mounted && reqId === bookmarkRequestId) {
        bookmarksLoading.value = false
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
    if (target.coverId && options.onRememberMedia) {
      options.onRememberMedia({
        videoId: target.videoId,
        title: target.title,
        authorName: target.authorName,
        coverId: target.coverId,
      })
    }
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
    reportCloudProgress(true, true, value.durationMs || value.positionMs)

    const isLastInQueue =
      queueStore.items.length <= 1 ||
      queueStore.currentIndex < 0 ||
      queueStore.currentIndex >= queueStore.items.length - 1

    // 0. Sleep timer end-of-track / end-of-queue (last track) intercepts BEFORE single-loop / Auto-Next
    if (sleepTimer.handleTrackEnded({ isLastInQueue })) {
      wanted.value = false
      store.playbackIntent = false
      return
    }

    // 0.25. Sleep timer end-of-queue on non-final track: advance sequentially even if autoNext is OFF or single/loop/shuffle
    if (sleepTimerStore.mode === 'end-of-queue' && !isLastInQueue) {
      const nextIdx = queueStore.currentIndex + 1
      const next = queueStore.items[nextIdx]
      if (next) {
        queueStore.setCurrentIndex(nextIdx)
        if (store.session?.videoId === next.videoId && next.partId && next.partId !== store.session.partId) {
          void selectPart(next.partId)
        } else {
          navigateToTarget({
            videoId: next.videoId,
            partId: next.partId || undefined,
            title: next.title,
            authorName: next.authorName,
            coverId: next.coverId,
          })
        }
        return
      }
    }

    // 0.5. Single-track repeat
    if (queueStore.playMode === 'single') {
      wanted.value = true
      store.playbackIntent = true
      void action(() => services.player.play())
      return
    }

    // Law 5: Strict auto-next gate (default OFF)
    if (!queueStore.autoNext) {
      return
    }

    // Tier 1: Active Play Queue
    if (queueStore.items.length > 0) {
      const next = queueStore.nextItem()
      if (next) {
        if (store.session?.videoId === next.videoId && next.partId && next.partId !== store.session.partId) {
          void selectPart(next.partId)
        } else {
          startAutoNextCountdown({
            videoId: next.videoId,
            partId: next.partId || undefined,
            title: next.title,
            authorName: next.authorName,
            coverId: next.coverId,
          })
        }
        return
      }
    }

    // Tier 2: Next Multi-Part in current video
    const parts = currentParts()
    const partIndex = parts.findIndex((p) => p.partId === store.session?.partId)
    if (partIndex >= 0 && partIndex + 1 < parts.length) {
      const nextPart = parts[partIndex + 1]!
      void selectPart(nextPart.partId)
      return
    }

    // Tier 3: Next ugc_season Episode (across sections)
    const nextSeasonEp = findAdjacentSeasonEpisode(currentSeason(), store.session?.videoId ?? '', 1)
    if (nextSeasonEp) {
      startAutoNextCountdown({
        videoId: nextSeasonEp.videoId,
        partId: nextSeasonEp.partId || undefined,
        title: nextSeasonEp.title,
        authorName: store.session?.authorName ?? '',
        coverId: nextSeasonEp.coverId || undefined,
      })
      return
    }

    // Tier 4: First Related Video (only if settings.showRelated is ON)
    if (settingsStore.showRelated) {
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
  let previewToastedKey = ''
  let lastBoundMediaKey = ''

  function resolveSessionEpId(videoId: string): number | undefined {
    const epMatch = /^ep(\d+)$/i.exec(videoId.trim())
    if (epMatch) {
      const parsed = Number(epMatch[1])
      if (Number.isSafeInteger(parsed) && parsed > 0) return parsed
    }
    const ctx = store.videoContext
    const ctxEpId = ctx && ctx.videoId === videoId ? ctx.detail?.pgc?.epId : undefined
    if (typeof ctxEpId === 'number' && Number.isSafeInteger(ctxEpId) && ctxEpId > 0) {
      return ctxEpId
    }
    return undefined
  }

  function accept(value: WebPlayerSnapshot) {
    const recovered = !!snapshot.value?.error && !value.error
    const nextReconnect = typeof value.reconnectCount === 'number' ? value.reconnectCount : 0
    if (nextReconnect > lastReconnectCount) {
      lastReconnectCount = nextReconnect
      showHudToast('已重新连接媒体流', 1_600)
    } else if (nextReconnect < lastReconnectCount) {
      lastReconnectCount = nextReconnect
    }
    snapshot.value = value
    publishSystemMedia(value)
    volume.value = value.volume
    if (value.volume > 0 && !sleepTimerStore.fading) lastNonZeroVolume = value.volume
    rate.value = value.rate
    if (value.nodes) nodes.value = value.nodes
    if (value.edges !== undefined) edges.value = value.edges
    const session = store.session
    if (session) {
      session.positionMs = value.positionMs
      session.durationMs = value.durationMs || session.durationMs
      session.playing = value.state === 'playing'
      session.rate = value.rate
    }
    if (!opening.value) {
      wanted.value = value.desired === 'playing'
      store.playbackIntent = wanted.value
    }
    if (value.error) message.value = userMessage(value.error)
    else if (recovered) message.value = ''
    if (value.isPreview && session) {
      const previewKey = `${session.videoId}:${session.partId}`
      if (previewToastedKey !== previewKey) {
        previewToastedKey = previewKey
        showHudToast('大会员专享，当前试看前段', 3_000)
      }
    }

    if (Number.isFinite(value.positionMs) && value.positionMs > 0) {
      lastKnownPositionMs = value.positionMs
    }
    // Periodic watch-history save & cloud progress heartbeat during active playback
    if (value.state === 'playing' && value.positionMs > 1000) {
      saveWatchHistory(false, value.positionMs)
      reportCloudProgress(false, false, value.positionMs)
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
    const errCode = typeof error === 'object' && error !== null && 'code' in error ? String((error as { code?: unknown }).code ?? '') : ''
    const raw = `${errCode} ${extractErrorDiagnostic(error)}`
    if (raw.includes('PLUGIN_ORDER_CONFLICT')) {
      return '插件的处理顺序存在冲突，请调整后重试。'
    }
    if (raw.includes('GRAPH_') || raw.includes('PLUGIN_PLAN_')) {
      return '这些播放效果暂时无法组合，请调整后重试。'
    }
    if (raw.includes('PLAYBACK_VIP_OR_CHARGING_REQUIRED')) {
      return '该视频需大会员或充电专属观看。'
    }
    if (raw.includes('PLAYBACK_PGC_VIP_ONLY')) {
      return '该剧集为大会员专享，暂无法播放。'
    }
    if (raw.includes('PLAYBACK_PGC_UNAVAILABLE')) {
      return '该剧集暂无可用播放流，请稍后重试。'
    }
    if (raw.includes('PLAYBACK_CHEESE_UNSUPPORTED') || raw.includes('UNSUPPORTED_CHEESE_COURSE')) {
      return 'B 站课堂内容暂不支持站内播放'
    }
    if (raw.includes('PLAYBACK_PGC_UNSUPPORTED')) {
      return '番剧或影视剧集暂不支持站内直接播放。'
    }
    if (raw.includes('PLAYBACK_REGION_RESTRICTED')) {
      return '该视频受地区版权限制，当前无法播放。'
    }
    if (raw.includes('PLAYBACK_VIDEO_UNAVAILABLE')) {
      return '该视频已失效或已被 UP 主删除。'
    }
    if (/MEDIA_HTTP_STATUS:(?:403|410)\b/.test(raw)) {
      return '视频流链接已失效或节点拒绝访问，请点击重试刷新节点。'
    }
    if (/MEDIA_HTTP_STATUS:5\d{2}\b|NetworkError|ERR_NETWORK|Load failed|Failed to [f]etch/i.test(raw)) {
      return '视频节点连接异常，请点击重试。'
    }
    if (/UnsupportedCodec/i.test(raw)) {
      return '当前设备暂不支持该视频的音视频编码格式。'
    }
    return humanizeAppError(error, '暂时无法播放，请重试。')
  }

  async function report(error: unknown) {
    const initial = userMessage(error)
    message.value = initial
    const conflict = extractErrorDiagnostic(error).match(/PLUGIN_ORDER_CONFLICT:([a-zA-Z0-9._,-]+)/)?.[1]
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

  async function bind(positionMs = store.session?.positionMs ?? 0, quality?: number, audioQuality?: number) {
    const session = store.session
    if (!session) return
    const prefVideo = settingsStore.settings.preferredVideoQuality
    const resolvedQuality = quality ?? (prefVideo !== 'auto' ? PREFERRED_VIDEO_QN[prefVideo] : (session.quality || 80))
    const resolvedAudioQuality = audioQuality ?? selection.value?.audioQuality ?? PREFERRED_AUDIO_ID[settingsStore.settings.preferredAudioQuality]
    const current = ++generation
    const nextMediaKey = `${session.videoId}:${session.partId}`
    if (lastBoundMediaKey && lastBoundMediaKey !== nextMediaKey) {
      clearHudToast()
    }
    lastBoundMediaKey = nextMediaKey
    pendingSeek = positionMs
    handledEndedEpoch = -1
    loopTriggeredEpoch = -1
    cancelAutoNext()
    clearTimeout(poll)
    opening.value = true
    store.syncRuntime({ opening: true })
    wanted.value = store.playbackIntent && !store.liveActive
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
      const epId = resolveSessionEpId(session.videoId)
      const result = await services.player.open({ videoId: session.videoId, partId: session.partId, ...(epId !== undefined ? { epId } : {}), quality: resolvedQuality, audioQuality: resolvedAudioQuality, positionMs, autoplay: false, nodes: nodes.value, edges: edges.value })
      if (!mounted || current !== generation) return
      if (result.selection) {
        selection.value = result.selection
        if (store.session && result.selection.videoQuality) {
          store.session.quality = result.selection.videoQuality
        }
      }
      accept(result)
      let acknowledged = result
      let appliedPosition = positionMs
      while (mounted && current === generation && pendingSeek !== appliedPosition) {
        appliedPosition = pendingSeek
        acknowledged = await services.player.seek(appliedPosition)
        accept(acknowledged)
      }
      const shouldPlay = () => wanted.value && store.playbackIntent && !store.liveActive
      if (!shouldPlay()) {
        wanted.value = false
        store.playbackIntent = false
      }
      while (mounted && current === generation && acknowledged.desired !== (shouldPlay() ? 'playing' : 'paused')) {
        const targetPlay = shouldPlay()
        acknowledged = await (targetPlay ? services.player.play() : services.player.pause())
        accept(acknowledged)
        if (!shouldPlay()) {
          wanted.value = false
          store.playbackIntent = false
        }
      }
      if (current !== generation) return
      opening.value = false
      store.syncRuntime({ opening: false })
      void observe(current)
    } catch (error) {
      if (current === generation) {
        opening.value = false
        store.syncRuntime({ opening: false })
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

  const sleepTimer = useSleepTimerController({
    isPlaying: () => wanted.value,
    getVolume: () => volume.value,
    async applyFadeVolume(nextVol: number) {
      const clamped = Math.max(0, Math.min(1, nextVol))
      volume.value = clamped
      if (typeof services.player?.volume === 'function') {
        await services.player.volume(clamped)
      }
    },
    async restoreVolume(savedVol: number) {
      const clamped = Math.max(0, Math.min(1, savedVol))
      volume.value = clamped
      if (clamped > 0) lastNonZeroVolume = clamped
      if (typeof services.player?.volume === 'function') {
        await services.player.volume(clamped)
      }
    },
    async pausePlayback() {
      actions.setBoostRate(false)
      cancelAutoNext()
      wanted.value = false
      store.playbackIntent = false
      saveWatchHistory(true)
      reportCloudProgress(true, false)
      if (!opening.value) {
        await action(() => services.player.pause())
      }
    },
    notify: showHudToast,
  })

  const actions = {
    togglePlayback() {
      cancelAutoNext()
      if (store.liveActive && !wanted.value) {
        wanted.value = false
        store.playbackIntent = false
        return
      }
      wanted.value = !wanted.value
      store.playbackIntent = wanted.value
      if (!wanted.value) {
        actions.setBoostRate(false)
        saveWatchHistory(true)
        reportCloudProgress(true, false)
      }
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
      if (!Number.isFinite(value)) return Promise.resolve(false)
      sleepTimer.onManualVolumeChange()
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
      savedRateBeforeBoost = null
      boostActive.value = false
      const clamped = Math.round(Math.max(0.5, Math.min(2, value)) * 100) / 100
      rate.value = clamped
      if (store.session) store.session.rate = clamped
      showHudToast(`倍速 ${Number(clamped.toFixed(2))}×`)
      return action(() => services.player.rate(clamped))
    },
    setBoostRate(active: boolean) {
      if (active) {
        if (boostActive.value || !store.session || !wanted.value) return
        savedRateBeforeBoost = rate.value
        boostActive.value = true
        if (rate.value < 2) {
          rate.value = 2
          store.session.rate = 2
          return action(() => services.player.rate(2))
        }
        return
      }
      if (!boostActive.value) return
      const restore = savedRateBeforeBoost
      savedRateBeforeBoost = null
      boostActive.value = false
      if (restore !== null && Math.abs(rate.value - restore) > 0.001) {
        rate.value = restore
        if (store.session) store.session.rate = restore
        return action(() => services.player.rate(restore))
      }
    },
    async requestVideoshot() {
      const session = store.session
      if (!session || !session.partId || typeof services.catalog?.videoshot !== 'function') return
      const cacheKey = `${session.videoId}::${session.partId}`
      const cached = videoshotCache.get(cacheKey)
      if (cached) {
        videoshot.value = cached.available ? cached : null
        return
      }
      const token = ++videoshotToken
      try {
        const res = await services.catalog.videoshot({
          videoId: session.videoId,
          cid: session.partId,
        })
        if (videoshotCache.size >= 16) {
          const oldest = videoshotCache.keys().next().value
          if (oldest !== undefined) videoshotCache.delete(oldest)
        }
        videoshotCache.set(cacheKey, res)
        if (!mounted || token !== videoshotToken) return
        if (store.session?.videoId === session.videoId && store.session?.partId === session.partId) {
          videoshot.value = res.available ? res : null
        }
      } catch {
        const empty: VideoShotData = {
          available: false,
          imgXLen: 0,
          imgYLen: 0,
          imgXSize: 0,
          imgYSize: 0,
          images: [],
          index: [],
        }
        videoshotCache.set(cacheKey, empty)
        if (mounted && token === videoshotToken) {
          videoshot.value = null
        }
      }
    },
    setVisibility(visible: boolean) {
      if (typeof services.player?.visibility === 'function') {
        return services.player.visibility(visible).catch(() => undefined)
      }
      return Promise.resolve(undefined)
    },
    toggleDanmaku() {
      if (!settingsStore.showDanmaku) return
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
    setLoopRange(
      startMs: number,
      endMs: number,
      opts: { seekAndPlay?: boolean; toast?: string } = {},
    ) {
      const maxDuration = currentDurationMs()
      const safeStart = Math.max(0, Math.round(startMs))
      let safeEnd = Math.max(safeStart + LOOP_MIN_SPAN_MS, Math.round(endMs))
      if (maxDuration > 0) {
        safeEnd = Math.min(maxDuration, safeEnd)
      }
      if (safeEnd <= safeStart) return
      loopA.value = safeStart
      loopB.value = safeEnd
      loopCount.value = 0
      loopTriggeredEpoch = -1
      showHudToast(opts.toast ?? `A-B 循环 ${duration(safeStart)} – ${duration(safeEnd)}`)
      if (opts.seekAndPlay !== false) {
        if (!wanted.value) {
          wanted.value = true
          store.playbackIntent = true
          void action(async () => {
            await services.player.seek(safeStart)
            return services.player.play()
          })
        } else {
          void actions.seek(safeStart)
        }
      }
    },
    toggleChapterLoop(chapter: VideoChapter) {
      const dur = currentDurationMs()
      const startMs = Math.max(0, Math.round(chapter.fromMs))
      const rawEnd = Math.max(Math.round(chapter.toMs), startMs + 600)
      const endMs = dur > 0 ? Math.min(dur, rawEnd) : rawEnd
      if (
        loopA.value !== null &&
        loopB.value !== null &&
        Math.abs(loopA.value - startMs) <= 250 &&
        Math.abs(loopB.value - endMs) <= 250
      ) {
        clearLoopState(false)
        showHudToast('已关闭章节循环')
        return
      }
      actions.setLoopRange(startMs, endMs, {
        seekAndPlay: true,
        toast: `已循环此章节（${chapter.title}）`,
      })
    },
    toggleCueLoop(cue: SubtitleCue) {
      const dur = currentDurationMs()
      const offset = subtitlesStore.offsetMs
      const startMs = Math.max(0, Math.round(cue.fromMs + offset - 200))
      const rawEnd = Math.max(Math.round(cue.toMs + offset + 200), startMs + 600)
      const endMs = dur > 0 ? Math.min(dur, rawEnd) : rawEnd
      if (
        loopA.value !== null &&
        loopB.value !== null &&
        Math.abs(loopA.value - startMs) <= 50 &&
        Math.abs(loopB.value - endMs) <= 50
      ) {
        clearLoopState(true)
        return
      }
      actions.setLoopRange(startMs, endMs, {
        seekAndPlay: true,
        toast: `已循环此句（${duration(startMs)} – ${duration(endMs)}）`,
      })
    },
    async saveBookmark(label: string) {
      const session = store.session
      if (!session || loopA.value === null || loopB.value === null || loopB.value <= loopA.value) return
      if (bookmarkSaving.value || typeof services.bookmarks?.save !== 'function') return
      bookmarkSaving.value = true
      bookmarkError.value = ''
      try {
        const res = await services.bookmarks.save({
          videoId: session.videoId,
          partId: session.partId,
          label: label.trim() || undefined,
          startMs: Math.round(loopA.value),
          endMs: Math.round(loopB.value),
        })
        bookmarks.value = res.items
        showHudToast(`已保存书签：${res.item.label}`)
      } catch {
        bookmarkError.value = '书签保存失败，请重试'
      } finally {
        bookmarkSaving.value = false
      }
    },
    applyBookmark(bm: PracticeBookmark) {
      actions.setLoopRange(bm.startMs, bm.endMs, {
        seekAndPlay: true,
        toast: `已加载书签：${bm.label}`,
      })
    },
    async removeBookmark(id: string) {
      const session = store.session
      const previous = [...bookmarks.value]
      bookmarks.value = bookmarks.value.filter((item) => item.id !== id)
      bookmarkError.value = ''
      if (typeof services.bookmarks?.remove !== 'function') return
      try {
        const res = await services.bookmarks.remove({
          videoId: session?.videoId,
          partId: session?.partId,
          id,
        })
        bookmarks.value = res.items
      } catch {
        bookmarks.value = previous
        bookmarkError.value = '删除书签失败，请重试'
      }
    },
    toggleSubtitles() {
      if (!settingsStore.showSubtitles) return
      if (!subtitlesActive.value) {
        if (!subtitlesStore.tracks.length) {
          showHudToast(subtitlesStore.needLogin ? '登录后可查看字幕' : '当前视频暂无字幕')
          return
        }
        subtitlesActive.value = true
        subtitlesStore.setPreference(true, settingsStore.settings.subtitlePreferredLan)
        if (!subtitlesStore.activeTrackId) {
          const picked = pickPreferredTrack(subtitlesStore.tracks, settingsStore.settings.subtitlePreferredLan)
          if (picked) {
            subtitlesStore.selectTrack(picked.id)
            void loadSubtitleCues(picked)
          }
        }
        showHudToast('字幕已开')
      } else {
        subtitlesActive.value = false
        subtitlesStore.setPreference(false)
        showHudToast('字幕已关')
      }
    },
    selectSubtitleTrack(trackId: string | null) {
      if (!settingsStore.showSubtitles) return
      if (!trackId) {
        subtitlesActive.value = false
        subtitlesStore.setPreference(false)
        showHudToast('字幕已关')
        return
      }
      const track = subtitlesStore.selectTrack(trackId)
      if (!track) return
      subtitlesActive.value = true
      settingsStore.patch({ subtitlePreferredLan: track.lan })
      if (services.settings?.update) {
        void services.settings.update({ subtitlePreferredLan: track.lan }).catch(() => {})
      }
      void loadSubtitleCues(track)
      showHudToast(`字幕：${track.lanDoc}`)
    },
    selectSecondarySubtitleTrack(trackId: string | null) {
      if (!settingsStore.showSubtitles) return
      subtitleSecondaryCuesToken++
      const trackToLoad = subtitlesStore.selectSecondaryTrack(trackId)
      if (!trackId) {
        showHudToast('双语字幕已关')
        return
      }
      if (trackToLoad) {
        void loadSecondarySubtitleCues(trackToLoad)
      }
      const chosen = subtitlesStore.secondaryTrack
      if (chosen) {
        showHudToast(`已开启双语：${chosen.lanDoc || chosen.lan}`)
      }
    },
    stepSubtitleOffset(deltaMs: number) {
      if (!settingsStore.showSubtitles) return
      subtitlesStore.stepOffsetMs(deltaMs)
      const ms = subtitlesStore.offsetMs
      const formatted = ms === 0 ? '0.0s' : `${ms > 0 ? '+' : ''}${(ms / 1000).toFixed(1)}s`
      showHudToast(`字幕偏移 ${formatted}`)
    },
    resetSubtitleOffset() {
      if (!settingsStore.showSubtitles) return
      subtitlesStore.resetOffset()
      showHudToast('字幕偏移已归零')
    },
    async importLocalLyrics() {
      if (!settingsStore.showSubtitles) return
      const session = store.session
      if (!session || typeof services.subtitles?.saveLocal !== 'function') return
      localLyricsError.value = ''
      try {
        const picked = await openTextFile(services, {
          accept: '.lrc,.srt,text/plain',
          filters: [{ name: '字幕文件', extensions: ['lrc', 'srt'] }],
          maxBytes: MAX_SUBTITLE_FILE_BYTES,
          tooLargeCode: 'SUBTITLE_TOO_LARGE',
          tooLargeMessage: '字幕文件不能超过 1 MB',
        })
        if (picked.canceled || !picked.content) return
        const parsed = parseSubtitleFile(
          picked.content,
          picked.filename,
          currentDurationMs() > 0 ? currentDurationMs() : undefined,
        )
        const fallbackLabel = (picked.filename ?? '外挂字幕').replace(/\.(lrc|srt|txt)$/i, '').trim()
        const label = parsed.title?.trim() || fallbackLabel || '外挂字幕'
        const saved = await services.subtitles.saveLocal({
          videoId: session.videoId,
          partId: session.partId || undefined,
          label,
          format: parsed.format,
          cues: parsed.cues,
          secondaryCues: parsed.secondaryCues,
        })
        subtitlesActive.value = true
        subtitlesStore.setLocalLyrics(saved, { activate: true })
        showHudToast(`已导入本地字幕：${saved.label}`)
      } catch (caught) {
        localLyricsError.value =
          caught instanceof SubtitleParseError
            ? caught.message
            : humanizeAppError(caught, '无法解析字幕文件，请检查 UTF-8 .srt / .lrc 格式')
      }
    },
    async exportLrc() {
      if (!settingsStore.showSubtitles || !subtitlesStore.cues.length) return
      const session = store.session
      localLyricsError.value = ''
      try {
        const title = session?.title || session?.videoId || 'lyrics'
        const content = formatCuesToLrc(subtitlesStore.cues, {
          title,
          creator: session?.authorName || '',
          secondaryCues: subtitlesStore.secondaryCues,
          offsetMs: subtitlesStore.offsetMs,
        })
        const safeName = title.replace(/[\\/:*?"<>|\r\n]+/g, ' ').trim().slice(0, 64) || 'lyrics'
        const res = await saveTextFile(services, {
          suggestedName: `${safeName}.lrc`,
          content,
          mimeType: 'text/plain;charset=utf-8',
          filters: [{ name: '字幕文件', extensions: ['lrc'] }],
        })
        if (res.saved && !res.canceled) {
          showHudToast('已导出字幕')
        }
      } catch {
        localLyricsError.value = '导出 .lrc 失败，请重试'
      }
    },
    async removeLocalLyrics() {
      if (!settingsStore.showSubtitles || !subtitlesStore.hasLocalLyrics) return
      const session = store.session
      if (!session || typeof services.subtitles?.removeLocal !== 'function') return
      localLyricsError.value = ''
      try {
        await services.subtitles.removeLocal({
          videoId: session.videoId,
          partId: session.partId || undefined,
        })
        const fallbackTrack = subtitlesStore.clearLocalLyrics()
        if (fallbackTrack && subtitlesStore.cuesStatus === 'idle') {
          void loadSubtitleCues(fallbackTrack)
        }
        showHudToast('已移除本地字幕')
      } catch {
        localLyricsError.value = '移除本地字幕失败，请重试'
      }
    },
    retrySubtitles() {
      void loadSubtitles()
    },
    toggleAudioFocus() {
      store.toggleAudioFocusMode()
      showHudToast(store.audioFocusMode ? '纯听省电模式已开启' : '已恢复视频画面')
    },
    setAudioFocusMode(enabled: boolean) {
      store.setAudioFocusMode(enabled)
      showHudToast(enabled ? '纯听省电模式已开启' : '已恢复视频画面')
    },
    selectSleepPreset(preset: SleepTimerPreset) {
      sleepTimer.selectPreset(preset)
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
    moveQueueItem(fromIndex: number, toIndex: number) {
      queueStore.moveItem(fromIndex, toIndex)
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
      settingsStore.patch({ autoPlayNext: enabled, autoNext: enabled })
      if (services.settings?.update) {
        void services.settings.update({ autoPlayNext: enabled, autoNext: enabled }).catch(() => {})
      }
    },
    selectSeasonEpisode(episode: VideoSeasonEpisode) {
      cancelAutoNext()
      if (store.session?.videoId === episode.videoId && episode.partId && episode.partId !== store.session.partId) {
        void selectPart(episode.partId)
        return
      }
      navigateToTarget({
        videoId: episode.videoId,
        partId: episode.partId || undefined,
        title: episode.title,
        authorName: store.session?.authorName ?? '',
        coverId: episode.coverId || undefined,
      })
    },
    enqueueSeason(season: VideoSeason) {
      const episodes = season.sections.flatMap((section) => section.episodes)
      if (!episodes.length) return
      const authorName = store.session?.authorName ?? ''
      const authorId = store.videoContext?.detail?.authorId ?? null
      const items: QueueItem[] = episodes.map((ep) => ({
        videoId: ep.videoId,
        partId: ep.partId,
        title: ep.title,
        authorName,
        authorId,
        coverId: ep.coverId || undefined,
        durationMs: ep.durationMs,
      }))
      queueStore.enqueueAll(items)
      if (store.session) {
        if (!queueStore.setCurrentByVideo(store.session.videoId, store.session.partId)) {
          queueStore.setCurrentByVideo(store.session.videoId)
        }
      }
      showHudToast(`已将合集 ${episodes.length} 集加入队列`)
    },
    playNext() {
      cancelAutoNext()
      // Tier 1: Active Play Queue
      if (queueStore.items.length > 0) {
        const next = queueStore.nextItem({ manual: true })
        if (next) {
          if (store.session?.videoId === next.videoId && next.partId && next.partId !== store.session.partId) {
            void selectPart(next.partId)
          } else {
            navigateToTarget({
              videoId: next.videoId,
              partId: next.partId || undefined,
              title: next.title,
              authorName: next.authorName,
              coverId: next.coverId,
            })
          }
          return
        }
      }
      // Tier 2: Next Multi-Part
      const parts = currentParts()
      const partIndex = parts.findIndex((p) => p.partId === store.session?.partId)
      if (partIndex >= 0 && partIndex + 1 < parts.length) {
        void selectPart(parts[partIndex + 1]!.partId)
        return
      }
      // Tier 3: Next ugc_season Episode
      const nextSeasonEp = findAdjacentSeasonEpisode(currentSeason(), store.session?.videoId ?? '', 1)
      if (nextSeasonEp) {
        navigateToTarget({
          videoId: nextSeasonEp.videoId,
          partId: nextSeasonEp.partId || undefined,
          title: nextSeasonEp.title,
          authorName: store.session?.authorName ?? '',
          coverId: nextSeasonEp.coverId || undefined,
        })
        return
      }
      // Tier 4: First Related Video (only if settings.showRelated is ON)
      if (settingsStore.showRelated) {
        const related = options.nextRelated?.() ?? null
        if (related) {
          navigateToTarget({
            videoId: related.videoId,
            title: related.title,
            authorName: related.authorName,
            coverId: related.coverId,
          })
        }
      }
    },
    playPrev() {
      cancelAutoNext()
      // Tier 1: Active Play Queue
      if (queueStore.items.length > 0) {
        const prev = queueStore.prevItem()
        if (prev) {
          if (store.session?.videoId === prev.videoId && prev.partId && prev.partId !== store.session.partId) {
            void selectPart(prev.partId)
          } else {
            navigateToTarget({
              videoId: prev.videoId,
              partId: prev.partId || undefined,
              title: prev.title,
              authorName: prev.authorName,
              coverId: prev.coverId,
            })
          }
          return
        }
      }
      // Tier 2: Prev Multi-Part
      const parts = currentParts()
      const partIndex = parts.findIndex((p) => p.partId === store.session?.partId)
      if (partIndex > 0) {
        void selectPart(parts[partIndex - 1]!.partId)
        return
      }
      // Tier 3: Prev ugc_season Episode
      const prevSeasonEp = findAdjacentSeasonEpisode(currentSeason(), store.session?.videoId ?? '', -1)
      if (prevSeasonEp) {
        navigateToTarget({
          videoId: prevSeasonEp.videoId,
          partId: prevSeasonEp.partId || undefined,
          title: prevSeasonEp.title,
          authorName: store.session?.authorName ?? '',
          coverId: prevSeasonEp.coverId || undefined,
        })
      }
    },
    confirmAutoNext,
    cancelAutoNext,
    showHudToast,
    async setNodes(value: ProcessingNodeSelection[]) {
      if (!await action(() => services.player.setNodes(value, snapshot.value?.graphRevision))) throw new Error(message.value)
    },
    getActiveNodes(): ProcessingNodeSelection[] {
      return nodes.value.map((node) => ({
        pluginId: node.pluginId,
        nodeId: node.nodeId,
        ...(node.instanceId ? { instanceId: node.instanceId } : {}),
        ...(node.parameters ? { parameters: { ...node.parameters } } : {}),
        ...(node.configuration ? { configuration: { ...node.configuration } } : {}),
      }))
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
    async toggleMiniMode() {
      const next = !store.desktopMiniMode
      if (typeof services.window?.setMiniMode !== 'function') {
        store.setDesktopMiniMode(false)
        return
      }
      const res = await services.window.setMiniMode(next)
      const applied = res.supported === false ? false : Boolean(res.enabled)
      store.setDesktopMiniMode(applied)
      if (applied && store.expanded) {
        store.expanded = false
      }
    },
    setAspectRatio(next: VideoAspectRatio) {
      aspectRatio.value = next
    },
    setMirrorHorizontal(next: boolean) {
      mirrorHorizontal.value = Boolean(next)
    },
    async captureScreenshot() {
      const session = store.session
      if (!session) return
      if (isSnapshotAudioOnly() || store.audioFocusMode) {
        showHudToast('纯音频模式暂不支持截帧', 2_000)
        return
      }
      if (typeof services.player?.captureFramePng !== 'function') {
        showHudToast('当前环境暂不支持截帧', 2_000)
        return
      }
      try {
        const blob = await services.player.captureFramePng()
        if (!blob) {
          showHudToast('当前画面尚未就绪', 1_800)
          return
        }
        const sec = Math.max(0, Math.floor(currentPositionMs() / 1000))
        const mm = String(Math.floor(sec / 60)).padStart(2, '0')
        const ss = String(sec % 60).padStart(2, '0')
        const safeId = (session.videoId || 'video').replace(/[^A-Za-z0-9_-]/g, '_')
        const res = await saveBinaryFile(services, {
          suggestedName: `${safeId}_${mm}-${ss}.png`,
          blob,
          mimeType: 'image/png',
          filters: [{ name: 'PNG 图片', extensions: ['png'] }],
        })
        if (res.saved) {
          showHudToast('已保存画面截图', 1_800)
        } else if (res.unsupported) {
          showHudToast('当前浏览器不支持直接保存截图', 2_400)
        }
      } catch {
        showHudToast('保存截图失败，请重试', 2_000)
      }
    },
    async ensureDownloadsLoaded() {
      downloadFeedback.value = ''
      if (downloadsStore.loaded || typeof services.downloads?.list !== 'function') return
      try {
        const snap = await services.downloads.list()
        downloadsStore.applySnapshot(snap)
      } catch {
        // Non-fatal: panel still works with empty local state
      }
    },
    async startOfflineDownload(mode: OfflineDownloadMode, quality?: number) {
      const session = store.session
      if (!session || downloadPending.value || typeof services.downloads?.start !== 'function') return
      downloadPending.value = true
      downloadFeedback.value = ''
      try {
        const detail = store.videoContext?.videoId === session.videoId ? store.videoContext.detail : null
        const part = currentParts().find((p) => p.partId === session.partId)
        const record = await services.downloads.start({
          videoId: session.videoId,
          partId: session.partId,
          mode,
          ...(mode === 'video'
            ? { quality: quality ?? session.quality ?? 80 }
            : {}),
          ...(selection.value?.audioQuality ? { audioQuality: selection.value.audioQuality } : {}),
          title: session.title,
          partTitle: part?.label,
          authorName: session.authorName,
          authorId: detail?.authorId ?? null,
          coverUrl: store.videoContext?.videoId === session.videoId ? store.videoContext.posterUrl : '',
          durationMs: session.durationMs,
        })
        downloadsStore.upsertRecord(record)
        showHudToast('已加入离线缓存队列', 1_800)
      } catch (caught) {
        const msg = humanizeAppError(caught, '加入离线缓存失败，请重试')
        downloadFeedback.value = msg
        showHudToast(msg, 2_200)
      } finally {
        downloadPending.value = false
      }
    },
    async startBatchOfflineDownload(
      items: readonly BatchDownloadSelectionItem[],
      mode: OfflineDownloadMode,
      quality?: number,
      batchOptions?: { stepDelayMs?: number },
    ): Promise<BatchDownloadResultSummary | null> {
      const session = store.session
      if (!session || downloadPending.value || typeof services.downloads?.start !== 'function') return null

      const seen = new Set<string>()
      const eligible: BatchDownloadSelectionItem[] = []
      for (const item of items) {
        const key = `${item.videoId}::${item.partId || ''}`
        if (!item.videoId || seen.has(key)) continue
        seen.add(key)
        const existing = downloadsStore.findByVideoPart(item.videoId, item.partId || undefined)
        const existingStatus = toDownloadCandidateStatus(existing)
        if (existingStatus === 'completed' || existingStatus === 'active') continue
        eligible.push(item)
        if (eligible.length >= MAX_BATCH_DOWNLOAD) break
      }

      if (eligible.length === 0) {
        const msg = '所选分集已缓存或正在下载中'
        downloadFeedback.value = msg
        showHudToast(msg, 2_000)
        return null
      }

      const detail = store.videoContext?.videoId === session.videoId ? store.videoContext.detail : null
      const fallbackCover = store.videoContext?.videoId === session.videoId ? store.videoContext.posterUrl : ''
      const delayMs = batchOptions?.stepDelayMs ?? BATCH_DOWNLOAD_STEP_DELAY_MS

      downloadPending.value = true
      downloadFeedback.value = ''

      let succeeded = 0
      let failed = 0
      let quotaExceeded = 0
      let lastFailureReason = ''

      try {
        for (let index = 0; index < eligible.length; index += 1) {
          if (index > 0 && delayMs > 0) {
            await new Promise((resolve) => setTimeout(resolve, delayMs))
          }
          const item = eligible[index]!
          try {
            const record = await services.downloads.start({
              videoId: item.videoId,
              partId: item.partId,
              mode,
              ...(mode === 'video'
                ? { quality: quality ?? session.quality ?? 80 }
                : {}),
              ...(selection.value?.audioQuality ? { audioQuality: selection.value.audioQuality } : {}),
              title: item.title || session.title,
              partTitle: item.partTitle,
              authorName: session.authorName,
              authorId: detail?.authorId ?? null,
              coverUrl: item.coverUrl || fallbackCover,
              durationMs: item.durationMs,
            })
            downloadsStore.upsertRecord(record)
            succeeded += 1
          } catch (caught) {
            if (isQuotaExceededError(caught)) {
              quotaExceeded = eligible.length - index
              break
            }
            failed += 1
            lastFailureReason = humanizeAppError(caught, '部分分集暂无法缓存')
          }
        }
      } finally {
        downloadPending.value = false
      }

      let message = ''
      if (quotaExceeded > 0) {
        message = succeeded > 0
          ? `已加入 ${succeeded} 集，剩余 ${quotaExceeded} 集因存储空间不足未添加`
          : '存储空间不足，未能加入缓存队列'
      } else if (failed > 0 && succeeded > 0) {
        message = `已入队 ${succeeded} 集，${failed} 集无法缓存`
      } else if (failed > 0 && succeeded === 0) {
        message = lastFailureReason || '所选分集暂无法缓存，请重试'
      } else {
        message = `已将 ${succeeded} 集加入离线缓存队列`
      }

      downloadFeedback.value = message
      showHudToast(message, 2_600)
      return {
        requested: eligible.length,
        succeeded,
        failed,
        quotaExceeded,
        message,
      }
    },
    report,
  }

  function dispatchMediaCommand(
    command: 'play' | 'pause' | 'pauseNoisy' | 'toggle' | 'next' | 'prev' | 'stop',
    _source: 'session' | 'desktop' | 'native',
  ) {
    const group =
      command === 'play' || command === 'pause' || command === 'pauseNoisy' || command === 'toggle'
        ? 'playback'
        : command
    const now = typeof performance !== 'undefined' ? performance.now() : Date.now()
    if (group === lastMediaKeyGroup && now - lastMediaKeyAt < 250) return
    lastMediaKeyAt = now
    lastMediaKeyGroup = group

    if (command === 'toggle') {
      actions.togglePlayback()
    } else if (command === 'play') {
      if (store.liveActive) return
      cancelAutoNext()
      wanted.value = true
      store.playbackIntent = true
      if (!opening.value) {
        if (snapshot.value?.state === 'idle') void bind(0)
        else void action(() => services.player.play())
      }
    } else if (command === 'pause' || command === 'pauseNoisy') {
      cancelAutoNext()
      actions.setBoostRate(false)
      const wasPlaying = wanted.value
      wanted.value = false
      store.playbackIntent = false
      saveWatchHistory(true)
      reportCloudProgress(true, false)
      if (!opening.value) void action(() => services.player.pause())
      const isForeground =
        !options.isBackground?.() && (typeof document === 'undefined' || !document.hidden)
      if (command === 'pauseNoisy' && wasPlaying && isForeground) {
        showHudToast('音频设备已断开，已暂停', 2_200)
      }
    } else if (command === 'stop') {
      actions.setBoostRate(false)
      cancelAutoNext()
      wanted.value = false
      store.playbackIntent = false
      saveWatchHistory(true)
      reportCloudProgress(true, false)
      if (!opening.value) void action(() => services.player.stop())
    } else if (command === 'next') {
      actions.playNext()
    } else if (command === 'prev') {
      actions.playPrev()
    }
  }

  function mediaCommand(command: MobileMediaCommand, positionMs?: number) {
    if (command === 'seek') {
      if (positionMs !== undefined && Number.isFinite(positionMs)) void actions.seek(positionMs)
      return
    }
    dispatchMediaCommand(command, 'native')
  }

  onMounted(() => {
    mounted = true
    window.__miaoMobileMediaCommand = mediaCommand
    store.attached = !!store.session
    if (systemMedia) {
      syncSystemMediaMetadata()
      systemMedia.setActionHandler('play', () => dispatchMediaCommand('play', 'session'))
      systemMedia.setActionHandler('pause', () => dispatchMediaCommand('pause', 'session'))
      systemMedia.setActionHandler('stop', () => dispatchMediaCommand('stop', 'session'))
      systemMedia.setActionHandler('seekto', event => { if (event.seekTime !== undefined) void actions.seek(event.seekTime * 1000) })
      systemMedia.setActionHandler('seekbackward', event => { void actions.seek((snapshot.value?.positionMs ?? 0) - (event.seekOffset ?? 10) * 1000) })
      systemMedia.setActionHandler('seekforward', event => { void actions.seek((snapshot.value?.positionMs ?? 0) + (event.seekOffset ?? 10) * 1000) })
      systemMedia.setActionHandler('nexttrack', () => dispatchMediaCommand('next', 'session'))
      systemMedia.setActionHandler('previoustrack', () => dispatchMediaCommand('prev', 'session'))
    }
    if (typeof services.events?.subscribe === 'function') {
      unsubscribeEvents = services.events.subscribe((event) => {
        const raw = event as { topic: string; payload?: unknown }
        if (raw.topic !== 'desktop.mediaKey') return
        const cmd = (raw.payload as { command?: string } | undefined)?.command
        if (cmd === 'toggle' || cmd === 'next' || cmd === 'prev' || cmd === 'stop') {
          dispatchMediaCommand(cmd, 'desktop')
        }
      })
    }
    syncDesktopMediaKeys(appStore.platform === 'desktop' && Boolean(store.session))
    void loadDanmaku(store.session?.partId)
    void loadSubtitles()
    if (settingsStore.showVideoChapters && !settingsStore.showSubtitles) {
      void loadChapters()
    }
    void loadBookmarks()
    if (typeof services.plugins?.list === 'function') {
      void services.plugins.list()
        .then((res) => {
          const map: Record<string, string> = {}
          for (const item of res.items ?? []) {
            if (item?.manifest?.id) map[item.manifest.id] = item.manifest.name
          }
          pluginNamesById.value = map
        })
        .catch(() => {})
    }
    void services.player.graph()
      .then(value => { nodes.value = value.nodes; edges.value = value.edges ?? null })
      .then(() => bind())
      .catch(report)
  })

  watch(
    () => store.playbackIntent,
    (next) => {
      if (wanted.value === next) return
      wanted.value = next
      if (!next) {
        cancelAutoNext()
        actions.setBoostRate(false)
        if (mounted && !opening.value && snapshot.value?.desired === 'playing') {
          void action(() => services.player.pause())
        }
      }
    },
  )

  watch(
    () => store.liveActive,
    (active) => {
      if (!active) return
      cancelAutoNext()
      actions.setBoostRate(false)
      wanted.value = false
      store.playbackIntent = false
      if (mounted && !opening.value && snapshot.value?.desired === 'playing') {
        void action(() => services.player.pause())
      }
    },
  )

  watch(() => store.session?.sessionId, () => {
    actions.setBoostRate(false)
    selection.value = undefined
    flacFallbackNotified = false
    previewToastedKey = ''
    clearHudToast()
    clearLoopState(false)
    cancelAutoNext()
    if (mounted) {
      store.attached = !!store.session
      syncSystemMediaMetadata()
      syncDesktopMediaKeys(appStore.platform === 'desktop' && Boolean(store.session))
      void bind()
    }
  })

  watch(
    () => `${store.session?.videoId ?? ''}::${store.session?.partId ?? ''}`,
    () => {
      videoshotToken++
      videoshot.value = null
    },
  )

  watch(
    () => [store.session?.videoId, store.session?.partId] as const,
    ([nextVideoId, partId], prev) => {
      if (!mounted) return
      if (prev && prev[0] && (prev[0] !== nextVideoId || prev[1] !== partId)) {
        clearHudToast()
        reportCloudProgress(true, false, lastKnownPositionMs, {
          videoId: prev[0],
          partId: prev[1] ?? '',
        })
        lastKnownPositionMs = 0
      }
      if (!partId || subtitlesStore.chaptersCid !== partId) {
        chaptersToken++
        subtitlesStore.clearChapters()
      }
      void loadDanmaku(partId)
      void loadSubtitles()
      if (settingsStore.showVideoChapters && !settingsStore.showSubtitles) {
        void loadChapters()
      }
      void loadBookmarks()
    },
  )

  watch(
    () => settingsStore.showVideoChapters,
    (enabled) => {
      if (!enabled) {
        chaptersToken++
        subtitlesStore.clearChapters()
      } else if (mounted && store.session && subtitlesStore.chaptersCid !== store.session.partId) {
        void loadChapters()
      }
    },
  )

  watch(
    () => settingsStore.showDanmaku,
    (enabled) => {
      if (!enabled) {
        danmakuRequestId++
        danmakuItems.value = []
        latestSentDanmaku.value = null
        sentDanmakuCount.value = 0
        danmakuError.value = ''
      } else if (mounted && store.session?.partId) {
        void loadDanmaku(store.session.partId)
      }
    },
  )

  watch(
    () => settingsStore.showSubtitles,
    (enabled) => {
      if (!enabled) {
        subtitleListToken++
        subtitleCuesToken++
        subtitleSecondaryCuesToken++
        subtitlesStore.reset()
      } else {
        subtitlesActive.value = true
        if (mounted && store.session) {
          void loadSubtitles()
        }
      }
    },
  )

  watch(
    () => settingsStore.autoPlayNext,
    (enabled) => {
      queueStore.setAutoNext(enabled)
    },
    { immediate: true },
  )

  watch(
    () => subtitlesStore.pendingLoopRequest,
    (req) => {
      if (!req) return
      if (req.clear) {
        if (req.kind === 'chapter') {
          clearLoopState(false)
          showHudToast('已关闭章节循环')
        } else {
          clearLoopState(true)
        }
      } else {
        const toast =
          req.kind === 'chapter'
            ? req.label
              ? `已循环此章节（${req.label}）`
              : `已循环此章节（${duration(req.startMs)} – ${duration(req.endMs)}）`
            : `已循环此句（${duration(req.startMs)} – ${duration(req.endMs)}）`
        actions.setLoopRange(req.startMs, req.endMs, {
          seekAndPlay: true,
          toast,
        })
      }
      subtitlesStore.clearPendingLoopRequest()
    },
  )

  watch(
    () => snapshot.value?.streamInfo?.audioFallbackReason,
    (reason) => {
      if (reason === 'flac-to-aac' && !flacFallbackNotified) {
        flacFallbackNotified = true
        showHudToast('当前设备不支持无损 FLAC，已自动回落高品质 AAC')
      }
    },
  )

  const activePluginNames = computed<string[]>(() => {
    const seen = new Set<string>()
    const names: string[] = []
    for (const node of nodes.value) {
      if (seen.has(node.pluginId)) continue
      seen.add(node.pluginId)
      names.push(pluginNamesById.value[node.pluginId] ?? node.pluginId)
    }
    return names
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
    if (queueStore.hasPrev) return true
    const parts = currentParts()
    const partIndex = parts.findIndex((p) => p.partId === store.session?.partId)
    if (partIndex > 0) return true
    return !!findAdjacentSeasonEpisode(currentSeason(), store.session?.videoId ?? '', -1)
  })

  const canNext = computed(() => {
    if (queueStore.hasNext) return true
    const parts = currentParts()
    const partIndex = parts.findIndex((p) => p.partId === store.session?.partId)
    if (partIndex >= 0 && partIndex + 1 < parts.length) return true
    if (findAdjacentSeasonEpisode(currentSeason(), store.session?.videoId ?? '', 1)) return true
    return settingsStore.showRelated && !!options.nextRelated?.()
  })

  const playbackBuffering = computed(
    () => opening.value || ['preparing', 'seeking', 'buffering'].includes(snapshot.value?.state ?? ''),
  )

  const activeCueIndex = computed(() => {
    if (!settingsStore.showSubtitles || !subtitlesActive.value || !subtitlesStore.activeTrackId || !subtitlesStore.cues.length) {
      return -1
    }
    return findActiveCueIndex(subtitlesStore.cues, currentPositionMs() - subtitlesStore.offsetMs)
  })

  const activeSubtitleText = computed(() =>
    activeCueIndex.value >= 0 ? (subtitlesStore.cues[activeCueIndex.value]?.text ?? '') : '',
  )

  const activeSecondarySubtitleText = computed(() => {
    if (
      !settingsStore.showSubtitles ||
      !subtitlesActive.value ||
      !subtitlesStore.activeTrackId ||
      !subtitlesStore.secondaryTrackId ||
      !subtitlesStore.secondaryCues.length
    ) {
      return ''
    }
    const idx = findActiveCueIndex(subtitlesStore.secondaryCues, currentPositionMs() - subtitlesStore.offsetMs)
    return idx >= 0 ? (subtitlesStore.secondaryCues[idx]?.text ?? '') : ''
  })

  watch(
    () => [appStore.platform, Boolean(store.session), options.posterUrl?.() ?? ''] as const,
    ([platform, hasSession]) => {
      if (!mounted) return
      syncSystemMediaMetadata()
      syncDesktopMediaKeys(platform === 'desktop' && hasSession)
    },
  )

  watchEffect(() => {
    rememberSessionMeta()
    store.setActiveSubtitleText(activeSubtitleText.value)
    subtitlesStore.setActiveLoopRange(
      loopA.value !== null && loopB.value !== null && loopB.value > loopA.value
        ? { startMs: loopA.value, endMs: loopB.value }
        : null,
    )
    store.syncRuntime({
      opening: opening.value,
      buffering: playbackBuffering.value,
      playbackError: message.value,
      loopActive: loopA.value !== null && loopB.value !== null,
      canPrev: canPrev.value,
      canNext: canNext.value,
    })
  })

  onUnmounted(() => {
    actions.setBoostRate(false)
    saveWatchHistory(true)
    reportCloudProgress(true, false)
    mounted = false
    generation++
    clearTimeout(poll)
    clearHudToast()
    cancelAutoNext()
    if (systemMedia) {
      for (const actionName of ['play', 'pause', 'stop', 'seekto', 'seekbackward', 'seekforward', 'nexttrack', 'previoustrack'] as MediaSessionAction[]) {
        systemMedia.setActionHandler(actionName, null)
      }
      systemMedia.playbackState = 'none'
      systemMedia.metadata = null
    }
    unsubscribeEvents?.()
    unsubscribeEvents = undefined
    syncDesktopMediaKeys(false)
    if (store.desktopMiniMode) {
      store.setDesktopMiniMode(false)
      if (typeof services.window?.setMiniMode === 'function') {
        void services.window.setMiniMode(false).catch(() => {})
      }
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
      audioQualities: [...(selection.value?.audioQualities ?? [])]
        .sort((a, b) => audioQualityRank(b) - audioQualityRank(a))
        .map(value => ({ value, label: audioQuality(value) })),
      streamInfo: snapshot.value?.streamInfo ?? null,
      activePluginNames: activePluginNames.value,
      audioQuality: selection.value?.audioQuality ?? 0,
      fullscreen: store.expanded,
      desktopMiniMode: store.desktopMiniMode,
      desktopMiniSupported: appStore.platform === 'desktop',
      qualityPending: opening.value,
      playbackBuffering: playbackBuffering.value,
      waitReason: snapshot.value?.waitReason ?? undefined,
      playbackError: message.value,
      playbackFailed: snapshot.value?.state === 'error',
      desiredPlaying: wanted.value,
      volume: volume.value,
      volumeLabel: `${Math.round(volume.value * 100)}%`,
      rate: rate.value,
      boostActive: boostActive.value,
      videoshot: videoshot.value,
      aspectRatio: aspectRatio.value,
      mirrorHorizontal: mirrorHorizontal.value,
      audioOnly: isSnapshotAudioOnly(),
      offlineSource: isSnapshotOffline(),
      isPreview: Boolean(
        snapshot.value?.isPreview
        || (store.videoContext?.videoId === store.session?.videoId && store.videoContext?.detail?.pgc?.isPreview),
      ),
      enablePlayerGestures: settingsStore.enablePlayerGestures,
      downloadPending: downloadPending.value,
      downloadFeedback: downloadFeedback.value,
      downloadCandidates: buildBatchDownloadCandidates({
        session: store.session,
        parts: currentParts(),
        season: currentSeason(),
        posterUrl: store.session && store.videoContext?.videoId === store.session.videoId ? store.videoContext.posterUrl : '',
        findDownload: (videoId, partId) => downloadsStore.findByVideoPart(videoId, partId),
      }),
      playbackRates: PLAYBACK_RATES,
      playbackRateLabel: `${Number(rate.value.toFixed(2))}×`,
      bufferedMs: bufferedMs.value,
      nodes: nodes.value,
      edges: edges.value,
      graphRevision: snapshot.value?.graphRevision ?? 0,
      danmakuItems: visibleDanmakuItems.value,
      danmakuCount: visibleDanmakuItems.value.length + sentDanmakuCount.value,
      danmakuSettings: danmakuSettings.value,
      latestSentDanmaku: latestSentDanmaku.value,
      danmakuSending: danmakuSending.value,
      danmakuError: danmakuError.value,
      danmakuRestoreDraft: danmakuRestoreDraft.value,
      loopA: loopA.value,
      loopB: loopB.value,
      loopCount: loopCount.value,
      parts: currentParts(),
      season: currentSeason(),
      queueItems: queueStore.items,
      currentQueueIndex: queueStore.currentIndex,
      playMode: queueStore.playMode,
      autoNext: queueStore.autoNext,
      autoNextTarget: autoNextTarget.value,
      autoNextSeconds: autoNextSeconds.value,
      canPrev: canPrev.value,
      canNext: canNext.value,
      hudToast: hudToast.value,
      audioFocusMode: store.audioFocusMode,
      activePluginCount: nodes.value.length,
      vocalActive: nodes.value.length > 0,
      subtitleTracks: subtitlesStore.tracks,
      subtitleCues: subtitlesStore.cues,
      subtitleActiveTrackId: subtitlesStore.activeTrackId,
      subtitleStatus: subtitlesStore.status,
      subtitleCuesStatus: subtitlesStore.cuesStatus,
      subtitleNeedLogin: subtitlesStore.needLogin,
      showDanmaku: settingsStore.showDanmaku,
      showSubtitles: settingsStore.showSubtitles,
      showVideoChapters: settingsStore.showVideoChapters,
      chapters: settingsStore.showVideoChapters ? subtitlesStore.chapters : [],
      hasLocalLyrics: settingsStore.showSubtitles && subtitlesStore.hasLocalLyrics,
      localLyricsError: settingsStore.showSubtitles ? localLyricsError.value : '',
      subtitleEnabled: settingsStore.showSubtitles && subtitlesActive.value,
      subtitleError: subtitlesStore.error ?? '',
      subtitleSecondaryTrackId: subtitlesStore.secondaryTrackId,
      subtitleSecondaryCues: subtitlesStore.secondaryCues,
      subtitleSecondaryCuesStatus: subtitlesStore.secondaryCuesStatus,
      subtitleOffsetMs: subtitlesStore.offsetMs,
      activeCueIndex: activeCueIndex.value,
      activeSubtitleText: activeSubtitleText.value,
      activeSecondarySubtitleText: activeSecondarySubtitleText.value,
      sleepMode: sleepTimerStore.mode,
      sleepPreset: sleepTimerStore.preset,
      sleepFormattedRemaining: sleepTimerStore.formattedRemaining,
      sleepFading: sleepTimerStore.fading,
      bookmarks: bookmarks.value,
      bookmarksLoading: bookmarksLoading.value,
      bookmarkSaving: bookmarkSaving.value,
      bookmarkError: bookmarkError.value,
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
    30216: '标准 · 64K AAC',
    30232: '清晰 · 132K AAC',
    30280: '高品质 · 192K AAC',
    30251: 'Hi-Res 无损 · FLAC',
  } as Record<number, string>)[value] ?? `音轨 ${value}`
}
