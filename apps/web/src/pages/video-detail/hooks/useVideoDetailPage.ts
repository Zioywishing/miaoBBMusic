import { computed, getCurrentInstance, getCurrentScope, onBeforeUnmount, onDeactivated, onScopeDispose, ref, toValue, watch, type MaybeRefOrGetter } from 'vue'
import type { NativeServices } from '@/services/NativeServices'
import {
  AppError,
  type FavoriteTreeNode,
  type PgcMeta,
  type VideoAiSummary,
  type VideoCardModel,
  type VideoDetailModel,
  type VideoPartModel,
  type VideoRelationModel,
  type VideoStatsModel,
  type VideoTag,
} from '@/types/app'
import type {
  FavoriteFolderOption,
  VideoAiSummaryPanelStatus,
  VideoAiSummaryState,
  VideoDetailErrorKind,
  VideoDetailViewModel,
} from '@/pages/video-detail/types'
import { useAuthStore } from '@/stores/auth'
import { useFavoriteStore } from '@/stores/favorites'
import { useHistoryStore } from '@/stores/history'
import { useMediaStore } from '@/stores/media'
import { usePlayerStore } from '@/stores/player'
import { useQueueStore } from '@/stores/queue'
import { useSettingsStore } from '@/stores/settings'
import { useSubtitlesStore } from '@/stores/subtitles'
import type { CloudResumeHint, VideoCloudProgress } from '@/types/history'
import { humanizeAppError } from '@/utils/errorMessage'
import { normalizeHistoryTimestampMs } from '@/utils/historyGroups'

const RESUME_MIN_MS = 5_000
const RESUME_END_MARGIN_MS = 10_000
const CLOUD_PROGRESS_TIMEOUT_MS = 1_500
const CLOUD_LEAD_THRESHOLD_MS = 10_000
const LOCAL_FRESH_GUARD_MS = 60_000
const RESUME_TOAST_DURATION_MS = 2_800

type ResumeSource = 'hint' | 'cloud-ugc' | 'cloud-pgc' | 'local'

interface ResolvedResumeCandidate {
  partId: string | null
  partNumber: number | null
  positionMs: number
  source: ResumeSource
}

export interface VideoDetailDeepLinkOptions {
  preferredPartNumber?: MaybeRefOrGetter<number | null | undefined>
  requestedStartMs?: MaybeRefOrGetter<number | null | undefined>
  onDeepLinkConsumed?: () => void
}

export function useVideoDetailPage(
  services: NativeServices,
  videoId: MaybeRefOrGetter<string>,
  navigate: (path: string) => void,
  preferredPartId?: MaybeRefOrGetter<string | null | undefined>,
  deepLink?: VideoDetailDeepLinkOptions,
) {
  const authStore = useAuthStore()
  const playerStore = usePlayerStore()
  const favoriteStore = useFavoriteStore()
  const historyStore = useHistoryStore()
  const mediaStore = useMediaStore()
  const queueStore = useQueueStore()
  const settingsStore = useSettingsStore()
  const subtitlesStore = useSubtitlesStore()

  const playbackStarted = ref(false)
  const playPending = ref('')
  const favoritePending = ref(false)
  const message = ref('')
  const playError = ref(false)
  const playErrorKind = ref<VideoDetailErrorKind>('network')
  const playErrorRetryable = ref(true)
  const loadErrorKind = ref<VideoDetailErrorKind>('network')
  const detail = ref<VideoDetailModel | null>(null)
  const status = ref<'loading' | 'ready' | 'error'>('loading')
  const related = ref<VideoCardModel[]>([])
  const relatedStatus = ref<'loading' | 'ready' | 'error'>('loading')
  const tags = ref<VideoTag[]>([])
  const tagsByVideo = new Map<string, VideoTag[]>()
  const favoriteDialogOpen = ref(false)
  const selectedFavoriteNodeId = ref(favoriteStore.tree.nodeId)
  const dismissedResumeVideoId = ref<string | null>(null)
  const deepLinkOverriddenVideoId = ref<string | null>(null)
  const cloudProgress = ref<VideoCloudProgress | null>(null)
  const cloudProgressVideoId = ref<string | null>(null)
  const resumeToast = ref('')
  const aiSummaryOpen = ref(false)
  const aiSummaryStatus = ref<VideoAiSummaryPanelStatus>('idle')
  const aiSummaryData = ref<VideoAiSummary | null>(null)
  const aiSummaryError = ref<string | null>(null)
  const aiSummaryKey = ref('')

  let loadIntent = 0
  let relatedIntent = 0
  let playIntent = 0
  let subtitlesIntent = 0
  let tagsIntent = 0
  let cloudProgressIntent = 0
  let aiSummaryIntent = 0
  let disposed = false
  let autoplayAttempted = false
  let createdSessionId: string | null = null
  let historyHydratePromise: Promise<void> | null = null
  let cloudProgressPromise: Promise<VideoCloudProgress | null> | null = null
  let cloudProgressPromiseVideoId: string | null = null
  let cancelActiveCloudProgressTimeout: (() => void) | null = null
  let resumeToastTimer: ReturnType<typeof setTimeout> | undefined

  function clearResumeToast() {
    if (resumeToastTimer !== undefined) {
      clearTimeout(resumeToastTimer)
      resumeToastTimer = undefined
    }
    resumeToast.value = ''
  }

  function flashResumeToast(text: string) {
    clearResumeToast()
    if (!text || disposed) return
    resumeToast.value = text
    resumeToastTimer = setTimeout(() => {
      resumeToastTimer = undefined
      resumeToast.value = ''
    }, RESUME_TOAST_DURATION_MS)
  }

  function cancelCloudProgressRequest() {
    cloudProgressIntent++
    if (cancelActiveCloudProgressTimeout) {
      const cancel = cancelActiveCloudProgressTimeout
      cancelActiveCloudProgressTimeout = null
      cancel()
    }
    cloudProgressPromise = null
    cloudProgressPromiseVideoId = null
  }

  function cancelPendingPlayback() {
    loadIntent++
    relatedIntent++
    playIntent++
    subtitlesIntent++
    tagsIntent++
    cancelCloudProgressRequest()
    clearResumeToast()
    const hadInFlightPlay = Boolean(playPending.value)
    autoplayAttempted = false
    playPending.value = ''
    playbackStarted.value = false
    favoriteDialogOpen.value = false
    const id = toValue(videoId)
    const currentSession = playerStore.session
    if (
      currentSession &&
      currentSession.videoId === id &&
      (createdSessionId === currentSession.sessionId || hadInFlightPlay) &&
      (playerStore.opening || !currentSession.playing)
    ) {
      playerStore.playbackIntent = false
    }
  }

  if (getCurrentInstance()) {
    onDeactivated(cancelPendingPlayback)
    onBeforeUnmount(cancelPendingPlayback)
  }

  if (getCurrentScope()) {
    onScopeDispose(() => {
      disposed = true
      cancelPendingPlayback()
    })
  }

  watch(
    () => settingsStore.showRelated,
    (enabled) => {
      if (disposed) return
      if (enabled) {
        if (related.value.length === 0 && toValue(videoId) && status.value === 'ready') {
          void loadRelated()
        }
      } else {
        relatedIntent++
        related.value = []
        relatedStatus.value = 'ready'
      }
    },
  )

  watch(
    () => settingsStore.showSubtitles,
    (enabled) => {
      if (disposed) return
      if (enabled) {
        if (detail.value) {
          const id = toValue(videoId)
          const partId =
            playerStore.session?.videoId === id
              ? playerStore.session.partId
              : detail.value.parts[0]?.partId
          void loadSubtitles(detail.value, partId)
        }
      } else {
        subtitlesIntent++
        subtitlesStore.reset()
      }
    },
  )

  watch(
    () => [
      true,
      settingsStore.syncCloudHistory,
      authStore.status,
    ] as const,
    ([enabled, syncEnabled, authStatus]) => {
      if (disposed) return
      if (authStatus !== 'authenticated') {
        resetAiSummary()
      }
      if (!syncEnabled || authStatus !== 'authenticated') {
        cancelCloudProgressRequest()
        cloudProgress.value = null
        cloudProgressVideoId.value = null
      }
      if (!enabled) return
      void hydrateHistoryIfNeeded()
      if (syncEnabled && authStatus === 'authenticated' && detail.value && !detail.value.pgc) {
        void ensureCloudProgress(detail.value)
      }
    },
  )

  async function loadRelated() {
    const intent = ++relatedIntent
    const id = toValue(videoId)
    if (!id || !settingsStore.showRelated || typeof services.catalog?.related !== 'function') {
      related.value = []
      relatedStatus.value = 'ready'
      return
    }
    relatedStatus.value = 'loading'
    try {
      const items = await services.catalog.related(id)
      if (disposed || intent !== relatedIntent || id !== toValue(videoId)) return
      related.value = items
      relatedStatus.value = 'ready'
    } catch {
      if (!disposed && intent === relatedIntent && id === toValue(videoId)) {
        relatedStatus.value = 'error'
      }
    }
  }

  async function loadTags() {
    const id = toValue(videoId)
    if (!id || typeof services.catalog?.tags !== 'function') {
      tags.value = []
      return
    }
    const cached = tagsByVideo.get(id)
    if (cached) {
      tagsByVideo.delete(id)
      tagsByVideo.set(id, cached)
      tags.value = cached
      return
    }
    const intent = ++tagsIntent
    try {
      const raw = await services.catalog.tags({
        videoId: id,
        bvid: detail.value?.bvid,
        aid: detail.value?.aid ?? undefined,
      })
      if (disposed || intent !== tagsIntent || id !== toValue(videoId)) return
      const seen = new Set<string>()
      const clean: VideoTag[] = []
      for (const item of raw ?? []) {
        const name = item?.tagName?.trim() ?? ''
        if (!name) continue
        const key = name.toLowerCase()
        if (seen.has(key)) continue
        seen.add(key)
        clean.push({ tagId: item.tagId, tagName: name })
        if (clean.length >= 12) break
      }
      tagsByVideo.delete(id)
      tagsByVideo.set(id, clean)
      if (tagsByVideo.size > 32) {
        const oldest = tagsByVideo.keys().next().value
        if (oldest !== undefined) tagsByVideo.delete(oldest)
      }
      tags.value = clean
    } catch {
      if (!disposed && intent === tagsIntent && id === toValue(videoId)) {
        tags.value = []
      }
    }
  }

  async function loadSubtitles(video: VideoDetailModel, partId?: string) {
    if (!settingsStore.showSubtitles) {
      subtitlesStore.reset()
      return
    }
    if (typeof services.subtitles?.list !== 'function') return
    const cidKey = (partId || video.parts[0]?.partId || video.videoId).trim()
    if (!cidKey) return
    if (subtitlesStore.cid === cidKey && (subtitlesStore.status === 'ready' || subtitlesStore.status === 'empty')) {
      return
    }
    const requestedId = toValue(videoId)
    const intent = ++subtitlesIntent
    subtitlesStore.beginTracks(cidKey)
    try {
      const result = await services.subtitles.list({
        videoId: video.videoId,
        bvid: video.bvid || undefined,
        aid: video.aid ?? undefined,
        partId: partId || video.parts[0]?.partId || undefined,
      })
      if (disposed || intent !== subtitlesIntent || requestedId !== toValue(videoId)) return
      const chosen = subtitlesStore.setTracks(cidKey, result.tracks, result.needLogin)
      if (chosen && subtitlesStore.cuesStatus === 'idle' && typeof services.subtitles.load === 'function') {
        subtitlesStore.beginCues()
        try {
          const loaded = await services.subtitles.load({
            url: chosen.subtitleUrl,
            cid: result.cid || cidKey,
            trackId: chosen.id,
          })
          if (disposed || intent !== subtitlesIntent || requestedId !== toValue(videoId)) return
          subtitlesStore.setCues(chosen.subtitleUrl, loaded.cues)
        } catch {
          if (!disposed && intent === subtitlesIntent) {
            subtitlesStore.failCues('字幕内容加载失败，请稍后重试')
          }
        }
      }
    } catch {
      if (!disposed && intent === subtitlesIntent && requestedId === toValue(videoId)) {
        subtitlesStore.failTracks('字幕加载失败，请稍后重试')
      }
    }
  }

  function hydrateHistoryIfNeeded(): Promise<void> {
    if (
      historyStore.loaded
      || typeof services.history?.list !== 'function'
    ) {
      return Promise.resolve()
    }
    if (historyHydratePromise) return historyHydratePromise
    const pending = services.history
      .list()
      .then((items) => {
        if (!disposed && !historyStore.loaded) {
          historyStore.setWatchHistory(items)
        }
      })
      .catch(() => undefined)
      .finally(() => {
        if (historyHydratePromise === pending) {
          historyHydratePromise = null
        }
      })
    historyHydratePromise = pending
    return pending
  }

  function hasExplicitPartRequest(parts: VideoPartModel[]): boolean {
    const requestedPartId = toValue(preferredPartId)
    const rawPartNumber = toValue(deepLink?.preferredPartNumber)
    return (
      Boolean(requestedPartId && parts.some((part) => part.partId === requestedPartId)) ||
      (typeof rawPartNumber === 'number' && Number.isFinite(rawPartNumber) && rawPartNumber >= 1)
    )
  }

  function hasExplicitDeepLink(parts: VideoPartModel[]): boolean {
    return hasExplicitPartRequest(parts) || resolveRequestedStartMs() !== null
  }

  function isAttachedSameVideo(id: string, parts: VideoPartModel[]): boolean {
    const session = playerStore.session
    return Boolean(
      playerStore.attached &&
      session?.videoId === id &&
      parts.some((candidate) => candidate.partId === session.partId),
    )
  }

  function findCloudResumeHint(
    id: string,
    video: VideoDetailModel | null,
  ): { key: string; hint: CloudResumeHint } | null {
    const direct = historyStore.cloudResumeHints[id]
    if (direct) return { key: id, hint: direct }
    if (video?.videoId && video.videoId !== id) {
      const canonical = historyStore.cloudResumeHints[video.videoId]
      if (canonical) return { key: video.videoId, hint: canonical }
    }
    return null
  }

  function clearMatchedCloudResumeHint(id: string, video: VideoDetailModel | null) {
    historyStore.clearCloudResumeHint(id)
    if (video?.videoId && video.videoId !== id) {
      historyStore.clearCloudResumeHint(video.videoId)
    }
  }

  function resolveHintCandidate(
    id: string,
    video: VideoDetailModel | null,
  ): ResolvedResumeCandidate | null {
    const found = findCloudResumeHint(id, video)
    if (!found) return null
    const parts = video?.parts ?? []
    const matched = found.hint.partId ? findPartById(parts, found.hint.partId) : null
    const targetDurationMs = matched?.part.durationMs || parts[0]?.durationMs || video?.durationMs || 0
    if (!isValidResumePosition(found.hint.positionMs, targetDurationMs, false)) {
      return null
    }
    return {
      partId: matched ? matched.part.partId : null,
      partNumber: matched ? matched.index + 1 : null,
      positionMs: found.hint.positionMs,
      source: 'hint',
    }
  }

  function shouldQueryUgcCloudProgress(id: string, video: VideoDetailModel): boolean {
    if (disposed || !id || video.pgc) return false
    if (authStore.status !== 'authenticated') return false
    if (settingsStore.syncCloudHistory === false) return false
    if (typeof services.catalog?.cloudProgress !== 'function') return false
    if (typeof navigator !== 'undefined' && navigator.onLine === false) return false
    if (hasExplicitDeepLink(video.parts)) return false
    if (isAttachedSameVideo(id, video.parts)) return false
    if (resolveHintCandidate(id, video)) return false
    return true
  }

  function ensureCloudProgress(video: VideoDetailModel): Promise<VideoCloudProgress | null> {
    const id = toValue(videoId)
    if (!shouldQueryUgcCloudProgress(id, video)) {
      return Promise.resolve(null)
    }
    if (cloudProgressVideoId.value === id) {
      return Promise.resolve(cloudProgress.value)
    }
    if (cloudProgressPromise && cloudProgressPromiseVideoId === id) {
      return cloudProgressPromise
    }
    cancelCloudProgressRequest()
    const intent = ++cloudProgressIntent
    const firstPartId = video.parts[0]?.partId?.trim() || ''
    let timeoutId: ReturnType<typeof setTimeout> | undefined
    let resolveTimeout: ((value: null) => void) | null = null
    const timeoutPromise = new Promise<null>((resolve) => {
      resolveTimeout = resolve
      timeoutId = setTimeout(() => {
        timeoutId = undefined
        if (cancelActiveCloudProgressTimeout === cancelTimeout) {
          cancelActiveCloudProgressTimeout = null
        }
        resolve(null)
      }, CLOUD_PROGRESS_TIMEOUT_MS)
    })
    const cancelTimeout = () => {
      if (timeoutId !== undefined) {
        clearTimeout(timeoutId)
        timeoutId = undefined
      }
      if (resolveTimeout) {
        const done = resolveTimeout
        resolveTimeout = null
        done(null)
      }
    }
    cancelActiveCloudProgressTimeout = cancelTimeout

    const requestPromise = services.catalog
      .cloudProgress({
        videoId: video.videoId,
        bvid: video.bvid || undefined,
        aid: video.aid ?? undefined,
        cid: firstPartId || undefined,
        partId: firstPartId || undefined,
      })
      .catch(() => null)

    const pending = Promise.race([requestPromise, timeoutPromise])
      .then((result) => {
        if (disposed || intent !== cloudProgressIntent || id !== toValue(videoId)) {
          return null
        }
        cloudProgress.value = result
        cloudProgressVideoId.value = id
        return result
      })
      .finally(() => {
        if (timeoutId !== undefined) {
          clearTimeout(timeoutId)
          timeoutId = undefined
        }
        if (cancelActiveCloudProgressTimeout === cancelTimeout) {
          cancelActiveCloudProgressTimeout = null
        }
        if (cloudProgressPromise === pending) {
          cloudProgressPromise = null
          cloudProgressPromiseVideoId = null
        }
      })

    cloudProgressPromise = pending
    cloudProgressPromiseVideoId = id
    return pending
  }

  function resolveResumeCandidate(
    id: string,
    currentDetail: VideoDetailModel | null,
    ugcCloud: VideoCloudProgress | null,
  ): ResolvedResumeCandidate | null {
    // Priority 3: CloudResumeHint injected by Cloud History or Watch Later
    const hintCandidate = resolveHintCandidate(id, currentDetail)
    if (hintCandidate) return hintCandidate

    const parts = currentDetail?.parts ?? []
    const localEntry =
      historyStore.watchHistory.find((item) => item.videoId === id) ??
      (currentDetail?.videoId && currentDetail.videoId !== id
        ? historyStore.watchHistory.find((item) => item.videoId === currentDetail.videoId)
        : undefined)
    const localMatch = localEntry?.partId ? findPartById(parts, localEntry.partId) : null
    const localDurationMs = localMatch?.part.durationMs || parts[0]?.durationMs || currentDetail?.durationMs || 0
    const localValid = Boolean(
      localEntry && isValidResumePosition(localEntry.positionMs, localDurationMs, false),
    )
    const localPosMs = localEntry?.positionMs ?? 0
    const localWatchedAtMs = localEntry ? normalizeHistoryTimestampMs(localEntry.watchedAt) : 0
    const localIsFresh =
      localWatchedAtMs > 0 && Date.now() - localWatchedAtMs < LOCAL_FRESH_GUARD_MS

    let cloudCandidate: ResolvedResumeCandidate | null = null
    if (
      authStore.status === 'authenticated' &&
      settingsStore.syncCloudHistory !== false &&
      currentDetail
    ) {
      if (currentDetail.pgc) {
        const pgc = currentDetail.pgc
        const sameEpisode =
          typeof pgc.lastEpId === 'number' &&
          pgc.lastEpId > 0 &&
          pgc.lastEpId === pgc.epId
        const pgcDurationMs = parts[0]?.durationMs || currentDetail.durationMs || 0
        if (
          sameEpisode &&
          !pgc.lastFinished &&
          isValidResumePosition(pgc.lastTimeMs, pgcDurationMs, false)
        ) {
          cloudCandidate = {
            partId: parts[0]?.partId ?? null,
            partNumber: null,
            positionMs: pgc.lastTimeMs,
            source: 'cloud-pgc',
          }
        }
      } else if (ugcCloud && !ugcCloud.finished) {
        const cidMatch = findPartByCid(parts, ugcCloud.cid)
        const targetDurationMs =
          cidMatch?.part.durationMs || parts[0]?.durationMs || currentDetail.durationMs || 0
        if (isValidResumePosition(ugcCloud.positionMs, targetDurationMs, ugcCloud.finished)) {
          cloudCandidate = {
            partId: cidMatch ? cidMatch.part.partId : null,
            partNumber: cidMatch ? cidMatch.index + 1 : null,
            positionMs: ugcCloud.positionMs,
            source: 'cloud-ugc',
          }
        }
      }
    }

    if (cloudCandidate) {
      if (!localEntry || localPosMs <= RESUME_MIN_MS) {
        return cloudCandidate
      }
      const defaultPartId = parts[0]?.partId ?? null
      const effectiveLocalPartId = localMatch?.part.partId ?? defaultPartId
      const effectiveCloudPartId = cloudCandidate.partId ?? defaultPartId
      const cloudPartDiffers = Boolean(
        cloudCandidate.partId &&
        effectiveLocalPartId &&
        effectiveCloudPartId !== effectiveLocalPartId,
      )
      if (
        !localIsFresh &&
        (cloudPartDiffers || cloudCandidate.positionMs > localPosMs + CLOUD_LEAD_THRESHOLD_MS)
      ) {
        return cloudCandidate
      }
    }

    if (localValid && localEntry) {
      return {
        partId: localMatch ? localMatch.part.partId : null,
        partNumber: localMatch ? localMatch.index + 1 : null,
        positionMs: localEntry.positionMs,
        source: 'local',
      }
    }

    return null
  }

  async function load() {
    const intent = ++loadIntent
    const id = toValue(videoId)
    playIntent++
    autoplayAttempted = false
    playbackStarted.value = false
    playPending.value = ''
    playError.value = false
    playErrorKind.value = 'network'
    playErrorRetryable.value = true
    loadErrorKind.value = 'network'
    message.value = ''
    cancelCloudProgressRequest()
    clearResumeToast()
    cloudProgress.value = null
    cloudProgressVideoId.value = null
    detail.value = null
    status.value = 'loading'
    tagsIntent++
    tags.value = tagsByVideo.get(id) ?? []
    resetAiSummary()
    if (dismissedResumeVideoId.value !== null && dismissedResumeVideoId.value !== id) {
      dismissedResumeVideoId.value = null
    }
    if (deepLinkOverriddenVideoId.value !== null && deepLinkOverriddenVideoId.value !== id) {
      deepLinkOverriddenVideoId.value = null
    }
    void loadRelated()
    void hydrateHistoryIfNeeded()
    try {
      const result = await services.catalog.getVideo(id)
      if (disposed || intent !== loadIntent || id !== toValue(videoId)) return
      detail.value = result
      status.value = 'ready'
      if (!result.pgc) {
        void ensureCloudProgress(result)
      }
      const requestedPartId = toValue(preferredPartId) ?? undefined
      const initialPartId =
        playerStore.session?.videoId === id
          ? playerStore.session.partId
          : (requestedPartId || result.parts[0]?.partId)
      void loadSubtitles(result, initialPartId)
    } catch (caught) {
      if (!disposed && intent === loadIntent && id === toValue(videoId)) {
        loadErrorKind.value = classifyPlaybackError(caught).kind
        status.value = 'error'
      }
    }
  }

  function resolveTargetPart(parts: VideoPartModel[]): VideoPartModel | undefined {
    const requestedPartId = toValue(preferredPartId)
    if (requestedPartId) {
      const byId = parts.find((part) => part.partId === requestedPartId)
      if (byId) return byId
    }
    const rawPartNumber = toValue(deepLink?.preferredPartNumber)
    if (typeof rawPartNumber === 'number' && Number.isFinite(rawPartNumber) && rawPartNumber >= 1 && parts.length > 0) {
      const clampedIndex = Math.max(0, Math.min(parts.length - 1, Math.floor(rawPartNumber) - 1))
      return parts[clampedIndex]
    }
    return parts[0]
  }

  function resolveRequestedStartMs(): number | null {
    const raw = toValue(deepLink?.requestedStartMs)
    if (typeof raw !== 'number' || !Number.isFinite(raw) || raw <= 0) return null
    return Math.floor(raw)
  }

  async function play(partId: string, startPositionMs?: number | null) {
    const intent = ++playIntent
    const id = toValue(videoId)
    playPending.value = partId
    playError.value = false
    message.value = ''
    clearResumeToast()
    try {
      const session = await services.playback.create({ videoId: id, partId }, detail.value ?? undefined)
      if (disposed || intent !== playIntent || id !== toValue(videoId) || playerStore.liveActive) return
      if (typeof startPositionMs === 'number' && Number.isFinite(startPositionMs) && startPositionMs > 0) {
        const maxStart = session.durationMs > 1_000 ? session.durationMs - 1_000 : session.durationMs
        session.positionMs = maxStart > 0 ? Math.min(Math.floor(startPositionMs), maxStart) : Math.floor(startPositionMs)
        deepLinkOverriddenVideoId.value = id
      }
      createdSessionId = session.sessionId
      playerStore.replace(session)
      playbackStarted.value = true
      if (!queueStore.setCurrentByVideo(id, partId)) {
        queueStore.setCurrentByVideo(id)
      }
      if (detail.value) {
        void loadSubtitles(detail.value, partId)
      }
    } catch (caught) {
      if (!disposed && intent === playIntent) {
        const classified = classifyPlaybackError(caught)
        playError.value = true
        playErrorKind.value = classified.kind
        playErrorRetryable.value = classified.retryable
        message.value = classified.message
      }
    } finally {
      if (intent === playIntent) playPending.value = ''
    }
  }

  async function autoplay() {
    if (disposed || playerStore.liveActive || autoplayAttempted || playbackStarted.value || playPending.value || status.value !== 'ready') return
    const parts = detail.value?.parts ?? []
    const requestedPartId = toValue(preferredPartId)
    const rawPartNumber = toValue(deepLink?.preferredPartNumber)
    const hasExplicitPart =
      Boolean(requestedPartId && parts.some((part) => part.partId === requestedPartId)) ||
      (typeof rawPartNumber === 'number' && Number.isFinite(rawPartNumber) && rawPartNumber >= 1)
    const startMs = resolveRequestedStartMs()
    const hasDeepLink =
      (typeof rawPartNumber === 'number' && Number.isFinite(rawPartNumber) && rawPartNumber >= 1) ||
      startMs !== null
    const part = resolveTargetPart(parts)
    if (!part) return
    autoplayAttempted = true
    const id = toValue(videoId)
    const session = playerStore.session
    if (
      playerStore.attached &&
      session?.videoId === id &&
      (!hasExplicitPart || session.partId === part.partId) &&
      parts.some((candidate) => candidate.partId === session.partId)
    ) {
      // Live global player already owns this video/part (e.g. returning from MiniPlayerBar):
      // dock seamlessly without creating a new session or altering paused/playing intent.
      playbackStarted.value = true
      if (!queueStore.setCurrentByVideo(id, session.partId)) {
        queueStore.setCurrentByVideo(id)
      }
      if (startMs !== null) {
        deepLinkOverriddenVideoId.value = id
        await seekTo(startMs)
      }
    } else if (
      !playerStore.attached &&
      !hasExplicitPart &&
      startMs === null &&
      settingsStore.settings.resumePlayback &&
      session?.videoId === id &&
      parts.some((candidate) => candidate.partId === session.partId)
    ) {
      playerStore.playbackIntent = true
      playbackStarted.value = true
      if (!queueStore.setCurrentByVideo(id, session.partId)) {
        queueStore.setCurrentByVideo(id)
      }
    } else {
      let targetPartId = part.partId
      let targetStartMs = startMs
      let cloudToastText = ''
      if (targetStartMs === null && !hasExplicitPart && settingsStore.settings.resumePlayback) {
        const intentSnapshot = playIntent
        const currentDetail = detail.value
        const hasValidHint = Boolean(resolveHintCandidate(id, currentDetail))
        if (!hasValidHint) {
          const tasks: Array<Promise<unknown>> = []
          if (!historyStore.loaded) {
            tasks.push(hydrateHistoryIfNeeded())
          }
          if (currentDetail && !currentDetail.pgc) {
            tasks.push(ensureCloudProgress(currentDetail))
          }
          if (tasks.length > 0) {
            await Promise.all(tasks)
            if (disposed || id !== toValue(videoId) || playIntent !== intentSnapshot) return
          }
        }
        const activeCloud = cloudProgressVideoId.value === id ? cloudProgress.value : null
        const candidate = resolveResumeCandidate(id, detail.value, activeCloud)
        if (candidate) {
          if (
            candidate.partId &&
            parts.some((candidatePart) => candidatePart.partId === candidate.partId)
          ) {
            targetPartId = candidate.partId
          }
          targetStartMs = candidate.positionMs
          dismissedResumeVideoId.value = id
          if (candidate.source === 'hint') {
            clearMatchedCloudResumeHint(id, detail.value)
          }
          if (candidate.source !== 'local') {
            cloudToastText = formatCloudResumeToast(candidate, parts, part.partId)
          }
        }
      }
      await play(targetPartId, targetStartMs)
      if (
        cloudToastText &&
        !disposed &&
        id === toValue(videoId) &&
        playbackStarted.value &&
        !playError.value
      ) {
        flashResumeToast(cloudToastText)
      }
    }
    if (hasDeepLink && !disposed && id === toValue(videoId)) {
      deepLink?.onDeepLinkConsumed?.()
    }
  }

  async function addFavorite() {
    if (favoritePending.value) return
    favoritePending.value = true
    message.value = ''
    try {
      await services.favorites.addVideo({ nodeId: selectedFavoriteNodeId.value, videoId: toValue(videoId) })
      favoriteDialogOpen.value = false
    } catch {
      message.value = '收藏失败，请重试。'
    } finally {
      favoritePending.value = false
    }
  }

  async function saveLocalFavorites(payload: { addNodeIds: string[]; removeNodeIds: string[] }) {
    if (favoritePending.value) return
    const id = toValue(videoId)
    if (!id) return
    if (!payload.addNodeIds.length && !payload.removeNodeIds.length) return
    favoritePending.value = true
    message.value = ''
    try {
      for (const nodeId of payload.addNodeIds) {
        await services.favorites.addVideo({ nodeId, videoId: id })
      }
      for (const nodeId of payload.removeNodeIds) {
        await services.favorites.removeVideo({ nodeId, videoId: id })
      }
    } catch {
      message.value = '收藏失败，请重试。'
    } finally {
      favoritePending.value = false
    }
  }

  function handleCloudFavoriteChanged(payload: { favorited: boolean; delta: number }) {
    if (!detail.value) return
    const currentRelation: VideoRelationModel = detail.value.relation ?? {
      liked: false,
      coined: 0,
      favorited: false,
      following: false,
    }
    const nextStats = detail.value.stats
      ? {
          ...detail.value.stats,
          favorite: Math.max(0, detail.value.stats.favorite + payload.delta),
        }
      : detail.value.stats
    detail.value = {
      ...detail.value,
      relation: {
        ...currentRelation,
        favorited: payload.favorited,
      },
      stats: nextStats,
    }
  }

  function enqueueCurrentVideo() {
    const current = detail.value
    if (!current) return
    const partId =
      playerStore.session?.videoId === current.videoId
        ? playerStore.session.partId
        : (current.parts[0]?.partId ?? '')
    const matchedPart = current.parts.find((part) => part.partId === partId)
    queueStore.enqueue({
      videoId: current.pgc?.epId ? `ep${current.pgc.epId}` : current.videoId,
      partId,
      title: dedupePgcTitle(current.title, current.pgc),
      authorName: current.authorName,
      authorId: current.authorId ?? null,
      coverId: current.coverId,
      durationMs: matchedPart?.durationMs ?? current.durationMs,
    })
  }

  async function seekTo(ms: number) {
    const targetMs = Math.max(0, Math.floor(ms))
    const id = toValue(videoId)
    dismissedResumeVideoId.value = id
    const parts = detail.value?.parts ?? []
    const targetPartId =
      (playerStore.session?.videoId === id
        ? playerStore.session.partId
        : (playPending.value || resolveTargetPart(parts)?.partId || parts[0]?.partId || '')) ||
      parts[0]?.partId ||
      ''
    const needsReopen =
      Boolean(playError.value) ||
      Boolean(playerStore.playbackError) ||
      Boolean(playPending.value) ||
      Boolean(playerStore.opening) ||
      (playerStore.session !== null && playerStore.session.videoId !== id) ||
      (playbackStarted.value && playerStore.session?.videoId !== id)
    if (needsReopen && targetPartId) {
      await play(targetPartId, targetMs)
      return
    }
    try {
      await services.player.seek(targetMs)
    } catch {
      if (targetPartId) {
        await play(targetPartId, targetMs)
      }
    }
  }

  async function resumeFromHistory() {
    const id = toValue(videoId)
    const activeCloud = cloudProgressVideoId.value === id ? cloudProgress.value : null
    const candidate = resolveResumeCandidate(id, detail.value, activeCloud)
    dismissedResumeVideoId.value = id
    if (candidate?.source === 'hint') {
      clearMatchedCloudResumeHint(id, detail.value)
    }
    if (!candidate || candidate.positionMs <= 0) return
    const parts = detail.value?.parts ?? []
    const currentPartId =
      playerStore.session?.videoId === id
        ? playerStore.session.partId
        : (playPending.value || parts[0]?.partId || '')
    if (
      candidate.partId &&
      candidate.partId !== currentPartId &&
      parts.some((part) => part.partId === candidate.partId)
    ) {
      await play(candidate.partId, candidate.positionMs)
      return
    }
    const targetPartId = currentPartId || parts[0]?.partId || ''
    const needsReopen =
      Boolean(playError.value) ||
      Boolean(playerStore.playbackError) ||
      Boolean(playPending.value) ||
      Boolean(playerStore.opening) ||
      (playbackStarted.value && playerStore.session?.videoId !== id)
    if (needsReopen && targetPartId) {
      await play(targetPartId, candidate.positionMs)
      return
    }
    await seekTo(candidate.positionMs)
    if (
      playbackStarted.value &&
      targetPartId &&
      playerStore.session?.videoId === id &&
      Math.abs((playerStore.session.positionMs ?? 0) - candidate.positionMs) > 3_000
    ) {
      await play(targetPartId, candidate.positionMs)
    }
  }

  function dismissResume() {
    dismissedResumeVideoId.value = toValue(videoId)
  }

  function syncRelation(relation: VideoRelationModel, stats: VideoStatsModel | null) {
    if (!detail.value) return
    detail.value = {
      ...detail.value,
      relation: { ...relation },
      stats: stats ? { ...stats } : detail.value.stats,
    }
  }

  function syncPgcFollow(following: boolean) {
    if (!detail.value?.pgc) return
    detail.value = {
      ...detail.value,
      pgc: {
        ...detail.value.pgc,
        following,
        followStatus: following ? (detail.value.pgc.followStatus ?? 2) : null,
      },
      relation: detail.value.relation
        ? { ...detail.value.relation, following }
        : { liked: false, coined: 0, favorited: false, following },
    }
  }

  function resolveActivePartId(id: string, parts: VideoPartModel[]): string {
    const preferredPart = resolveTargetPart(parts)
    return playerStore.session?.videoId === id
      ? playerStore.session.partId
      : (playPending.value || preferredPart?.partId || parts[0]?.partId || '')
  }

  const activePartIdRef = computed(() => {
    const id = toValue(videoId)
    const parts: VideoPartModel[] = detail.value?.parts ?? []
    return resolveActivePartId(id, parts)
  })

  function canShowAiSummary(id: string, currentDetail: VideoDetailModel | null, partId: string): boolean {
    if (authStore.status !== 'authenticated') return false
    if (!currentDetail || currentDetail.pgc) return false
    const trimmedId = id.trim()
    if (!trimmedId || /^(?:ep|ss)\d+$/i.test(trimmedId)) return false
    const bvid = (currentDetail.bvid || '').trim()
    if (!bvid) return false
    return Boolean(partId.trim())
  }

  function resetAiSummary() {
    aiSummaryIntent += 1
    aiSummaryOpen.value = false
    aiSummaryStatus.value = 'idle'
    aiSummaryData.value = null
    aiSummaryError.value = null
    aiSummaryKey.value = ''
  }

  watch(
    () => `${toValue(videoId)}::${activePartIdRef.value}`,
    (nextKey, prevKey) => {
      if (prevKey !== undefined && nextKey !== prevKey) {
        resetAiSummary()
      }
    },
  )

  async function loadAiSummary(force = false) {
    const id = toValue(videoId)
    const currentDetail = detail.value
    const partId = activePartIdRef.value
    if (!canShowAiSummary(id, currentDetail, partId) || !currentDetail) return
    if (typeof services.catalog?.aiSummary !== 'function') {
      aiSummaryStatus.value = 'unsupported'
      aiSummaryData.value = null
      aiSummaryError.value = null
      return
    }
    const key = `${id}::${partId}`
    if (
      !force &&
      aiSummaryKey.value === key &&
      (aiSummaryStatus.value === 'loading' ||
        aiSummaryStatus.value === 'available' ||
        aiSummaryStatus.value === 'empty' ||
        aiSummaryStatus.value === 'unsupported')
    ) {
      return
    }
    const intent = ++aiSummaryIntent
    aiSummaryKey.value = key
    aiSummaryStatus.value = 'loading'
    aiSummaryError.value = null

    const trimmedPart = partId.trim()
    const numericCid = /^\d+$/.test(trimmedPart) ? Number(trimmedPart) : undefined

    try {
      const result = await services.catalog.aiSummary({
        bvid: currentDetail.bvid || undefined,
        videoId: currentDetail.videoId,
        ...(numericCid && numericCid > 0 ? { cid: numericCid } : {}),
        partId: trimmedPart || undefined,
        upMid: currentDetail.authorId || undefined,
      })
      if (
        disposed ||
        intent !== aiSummaryIntent ||
        id !== toValue(videoId) ||
        activePartIdRef.value !== partId
      ) {
        return
      }
      aiSummaryData.value = result
      aiSummaryError.value = null
      if (
        result.status === 'available' &&
        (result.summary.trim().length > 0 || result.outline.length > 0)
      ) {
        aiSummaryStatus.value = 'available'
      } else if (result.status === 'unsupported') {
        aiSummaryStatus.value = 'unsupported'
      } else {
        aiSummaryStatus.value = 'empty'
      }
    } catch (caught) {
      if (
        disposed ||
        intent !== aiSummaryIntent ||
        id !== toValue(videoId) ||
        activePartIdRef.value !== partId
      ) {
        return
      }
      aiSummaryData.value = null
      aiSummaryStatus.value = 'error'
      aiSummaryError.value = humanizeAppError(caught, 'AI 视频总结加载失败，请稍后重试。')
    }
  }

  function toggleAiSummary(nextOpen: boolean) {
    const id = toValue(videoId)
    const partId = activePartIdRef.value
    if (!canShowAiSummary(id, detail.value, partId)) {
      aiSummaryOpen.value = false
      return
    }
    aiSummaryOpen.value = Boolean(nextOpen)
    if (aiSummaryOpen.value) {
      void loadAiSummary(false)
    }
  }

  function retryAiSummary() {
    const id = toValue(videoId)
    const partId = activePartIdRef.value
    if (!canShowAiSummary(id, detail.value, partId)) return
    aiSummaryOpen.value = true
    void loadAiSummary(true)
  }

  return {
    vm: computed(() => {
      const id = toValue(videoId)
      const parts: VideoPartModel[] = detail.value?.parts ?? []
      const preferredPart = resolveTargetPart(parts)
      const activePartId =
        playerStore.session?.videoId === id
          ? playerStore.session.partId
          : (playPending.value || preferredPart?.partId || parts[0]?.partId || '')
      const activeCloud = cloudProgressVideoId.value === id ? cloudProgress.value : null
      const hasDeepLinkStart =
        hasExplicitPartRequest(parts) ||
        resolveRequestedStartMs() !== null ||
        deepLinkOverriddenVideoId.value === id
      const showManualResumeBanner =
        !settingsStore.settings.resumePlayback || settingsStore.showResumePrompt
      const resumeCandidate =
        showManualResumeBanner &&
        !hasDeepLinkStart &&
        dismissedResumeVideoId.value !== id
          ? resolveResumeCandidate(id, detail.value, activeCloud)
          : null
      const resumePositionMs = resumeCandidate ? resumeCandidate.positionMs : null
      const resumeLabel = resumeCandidate
        ? parts.length > 1 &&
          resumeCandidate.partNumber !== null &&
          resumeCandidate.partId !== null &&
          resumeCandidate.partId !== activePartId
          ? `P${resumeCandidate.partNumber} ${formatTimestamp(resumeCandidate.positionMs)}`
          : formatTimestamp(resumeCandidate.positionMs)
        : ''

      return {
        status: status.value,
        rawDetail: detail.value,
        detail: detail.value
          ? {
              ...mapDetail(detail.value),
              coverUrl: mediaStore.previews[id]?.coverUrl ?? detail.value.coverId,
            }
          : null,
        parts,
        preview: mediaStore.previews[id] ?? null,
        playbackStarted: playbackStarted.value,
        playPending: playPending.value,
        playError: playError.value,
        playErrorKind: playErrorKind.value,
        playErrorRetryable: playErrorRetryable.value,
        loadErrorKind: loadErrorKind.value,
        favoritePending: favoritePending.value,
        message: message.value,
        favoriteDialogOpen: favoriteDialogOpen.value,
        favoriteFolders: flattenFolders(favoriteStore.tree),
        localCheckedIds: collectCheckedFolderIds(favoriteStore.tree, id),
        selectedFavoriteNodeId: selectedFavoriteNodeId.value,
        alreadyFavorite: containsVideo(favoriteStore.tree, id),
        related: related.value,
        relatedStatus: relatedStatus.value,
        tags: tags.value,
        nextRelated: related.value[0] ?? null,
        resumePositionMs,
        resumeLabel,
        resumeToast: resumeToast.value,
        activePartId,
        aiSummary: {
          visible: canShowAiSummary(id, detail.value, activePartId),
          open: aiSummaryOpen.value,
          status: aiSummaryStatus.value,
          data: aiSummaryData.value,
          errorMessage: aiSummaryError.value,
        } satisfies VideoAiSummaryState,
      }
    }),
    actions: {
      load,
      loadRelated,
      loadTags,
      play,
      autoplay,
      retryAutoplay: () => {
        autoplayAttempted = false
        return autoplay()
      },
      deactivate: cancelPendingPlayback,
      resume: () => {
        if (playerStore.session?.videoId === toValue(videoId)) playbackStarted.value = true
      },
      stopPlayback: () => {
        playbackStarted.value = false
      },
      back: () => navigate('/search'),
      openFavorite: () => {
        favoriteDialogOpen.value = true
      },
      closeFavorite: () => {
        favoriteDialogOpen.value = false
      },
      selectFavoriteFolder: (nodeId: string) => {
        selectedFavoriteNodeId.value = nodeId
      },
      addFavorite,
      saveLocalFavorites,
      handleCloudFavoriteChanged,
      enqueueCurrentVideo,
      seekTo,
      resumeFromHistory,
      dismissResume,
      syncRelation,
      syncPgcFollow,
      toggleAiSummary,
      retryAiSummary,
    },
  }
}

function classifyPlaybackError(caught: unknown): {
  kind: VideoDetailErrorKind
  message: string
  retryable: boolean
} {
  // arch-allow-raw-error: internal classifier string (returns hardcoded Chinese copy only)
  const raw =
    caught instanceof AppError
      ? `${caught.code} ${caught.message}`
      : caught instanceof Error
        ? caught.message
        : String(caught ?? '')
  if (raw.includes('PLAYBACK_CHEESE_UNSUPPORTED') || raw.includes('课堂')) {
    return { kind: 'cheese', message: 'B 站课堂内容暂不支持站内播放', retryable: false }
  }
  if (
    raw.includes('PLAYBACK_REGION_RESTRICTED') ||
    raw.includes('PLAYBACK_PGC_GEO_BLOCKED') ||
    raw.includes('-10403')
  ) {
    return { kind: 'region', message: '当前地区暂无播放版权', retryable: false }
  }
  if (
    raw.includes('PLAYBACK_PGC_VIP_ONLY') ||
    raw.includes('PLAYBACK_VIP_OR_CHARGING_REQUIRED')
  ) {
    return { kind: 'vip', message: '该剧集为大会员专享，暂无法播放', retryable: false }
  }
  return { kind: 'network', message: '暂时无法开始播放，请重试。', retryable: true }
}

function dedupePgcTitle(title: string, pgc?: PgcMeta | null): string {
  const trimmed = title.trim()
  if (!pgc) return trimmed
  const season = pgc.seasonTitle?.trim() ?? ''
  if (!season) return trimmed
  const wrapped = `《${season}》`
  if (trimmed.startsWith(`${wrapped}${wrapped}`)) {
    return trimmed.slice(wrapped.length)
  }
  if (trimmed.startsWith(`${wrapped} ${wrapped}`)) {
    return trimmed.slice(wrapped.length + 1)
  }
  return trimmed
}

function mapDetail(detail: VideoDetailModel): VideoDetailViewModel {
  return {
    videoId: detail.videoId,
    bvid: detail.bvid,
    aid: detail.aid ?? null,
    title: dedupePgcTitle(detail.title, detail.pgc),
    coverUrl: detail.coverId,
    authorId: detail.authorId ?? null,
    authorName: detail.authorName,
    authorAvatar: detail.authorAvatar ?? null,
    plays: detail.plays,
    danmakuCount: detail.danmakuCount ?? null,
    pubdate: detail.pubdate ?? null,
    durationLabel: formatDuration(detail.durationMs),
    tone: detail.tone,
    description: detail.description,
    partCountLabel: `共 ${detail.parts.length} P`,
    multipart: detail.parts.length > 1,
    parts: detail.parts.map((part) => ({
      partId: part.partId,
      label: part.label,
      durationLabel: formatDuration(part.durationMs),
    })),
    stats: detail.stats ?? null,
    relation: detail.relation ?? null,
    season: detail.season ?? null,
    pgc: detail.pgc ?? null,
    staff: detail.staff ? [...detail.staff] : [],
  }
}

function flattenFolders(root: FavoriteTreeNode, depth = 0): FavoriteFolderOption[] {
  return [
    { nodeId: root.nodeId, label: root.label, depth },
    ...root.nodes.flatMap((node) => flattenFolders(node, depth + 1)),
  ]
}

function collectCheckedFolderIds(root: FavoriteTreeNode, videoId: string): string[] {
  const ids: string[] = []
  if (root.videoIds.includes(videoId)) ids.push(root.nodeId)
  for (const child of root.nodes) {
    ids.push(...collectCheckedFolderIds(child, videoId))
  }
  return ids
}

function containsVideo(root: FavoriteTreeNode, videoId: string): boolean {
  return root.videoIds.includes(videoId) || root.nodes.some((node) => containsVideo(node, videoId))
}

function formatDuration(value: number): string {
  return `${Math.floor(value / 60_000)}:${String(Math.floor((value % 60_000) / 1_000)).padStart(2, '0')}`
}

function formatTimestamp(ms: number): string {
  const totalSec = Math.max(0, Math.floor(ms / 1000))
  const hours = Math.floor(totalSec / 3600)
  const mins = Math.floor((totalSec % 3600) / 60)
  const secs = totalSec % 60
  if (hours > 0) {
    return `${hours}:${String(mins).padStart(2, '0')}:${String(secs).padStart(2, '0')}`
  }
  return `${String(mins).padStart(2, '0')}:${String(secs).padStart(2, '0')}`
}

function isValidResumePosition(
  positionMs: number | null | undefined,
  durationMs: number,
  finished = false,
): positionMs is number {
  if (finished) return false
  if (typeof positionMs !== 'number' || !Number.isFinite(positionMs) || positionMs < RESUME_MIN_MS) {
    return false
  }
  if (durationMs > 0 && positionMs >= durationMs - RESUME_END_MARGIN_MS) {
    return false
  }
  return true
}

function findPartById(
  parts: VideoPartModel[],
  partId: string | null | undefined,
): { part: VideoPartModel; index: number } | null {
  const normalized = partId?.trim() ?? ''
  if (!normalized) return null
  const index = parts.findIndex((candidate) => candidate.partId === normalized)
  if (index < 0) return null
  return { part: parts[index]!, index }
}

function findPartByCid(
  parts: VideoPartModel[],
  cid: number | null | undefined,
): { part: VideoPartModel; index: number } | null {
  if (typeof cid !== 'number' || !Number.isFinite(cid) || cid <= 0) return null
  const cidStr = String(Math.floor(cid))
  const index = parts.findIndex((candidate) => candidate.partId === cidStr)
  if (index < 0) return null
  return { part: parts[index]!, index }
}

function formatCloudResumeToast(
  candidate: ResolvedResumeCandidate,
  parts: VideoPartModel[],
  defaultPartId: string,
): string {
  const timeLabel = formatTimestamp(candidate.positionMs)
  if (
    parts.length > 1 &&
    candidate.partNumber !== null &&
    candidate.partNumber >= 1 &&
    candidate.partId &&
    candidate.partId !== defaultPartId
  ) {
    return `已续播至 P${candidate.partNumber} ${timeLabel}`
  }
  return `已续播至 ${timeLabel}`
}
