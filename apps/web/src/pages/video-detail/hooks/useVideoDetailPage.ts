import { computed, getCurrentInstance, getCurrentScope, onBeforeUnmount, onDeactivated, onScopeDispose, ref, toValue, watch, type MaybeRefOrGetter } from 'vue'
import type { NativeServices } from '@/services/NativeServices'
import {
  AppError,
  type FavoriteTreeNode,
  type PgcMeta,
  type VideoCardModel,
  type VideoDetailModel,
  type VideoPartModel,
  type VideoRelationModel,
  type VideoStatsModel,
  type VideoTag,
} from '@/types/app'
import type {
  FavoriteFolderOption,
  VideoDetailErrorKind,
  VideoDetailViewModel,
} from '@/pages/video-detail/types'
import { useFavoriteStore } from '@/stores/favorites'
import { useHistoryStore } from '@/stores/history'
import { useMediaStore } from '@/stores/media'
import { usePlayerStore } from '@/stores/player'
import { useQueueStore } from '@/stores/queue'
import { useSettingsStore } from '@/stores/settings'
import { useSubtitlesStore } from '@/stores/subtitles'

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

  let loadIntent = 0
  let relatedIntent = 0
  let playIntent = 0
  let subtitlesIntent = 0
  let tagsIntent = 0
  let disposed = false
  let autoplayAttempted = false
  let createdSessionId: string | null = null
  let historyHydratePromise: Promise<void> | null = null

  function cancelPendingPlayback() {
    loadIntent++
    relatedIntent++
    playIntent++
    subtitlesIntent++
    tagsIntent++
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
    () => settingsStore.settings.resumePlayback || settingsStore.showResumePrompt,
    (enabled) => {
      if (disposed || !enabled) return
      void hydrateHistoryIfNeeded()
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
      (!settingsStore.settings.resumePlayback && !settingsStore.showResumePrompt)
      || historyStore.loaded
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
    detail.value = null
    status.value = 'loading'
    tagsIntent++
    tags.value = tagsByVideo.get(id) ?? []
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
      if (targetStartMs === null && !hasExplicitPart && settingsStore.settings.resumePlayback) {
        const intentSnapshot = playIntent
        if (!historyStore.loaded) {
          await hydrateHistoryIfNeeded()
          if (disposed || id !== toValue(videoId) || playIntent !== intentSnapshot) return
        }
        const progress = historyStore.getProgress(id)
        if (progress && progress.positionMs > 5_000) {
          const totalDurationMs = detail.value?.durationMs || 0
          const nearEnd = totalDurationMs > 15_000 && progress.positionMs >= totalDurationMs - 5_000
          if (!nearEnd) {
            if (progress.partId && parts.some((candidate) => candidate.partId === progress.partId)) {
              targetPartId = progress.partId
            }
            targetStartMs = progress.positionMs
            dismissedResumeVideoId.value = id
          }
        }
      }
      await play(targetPartId, targetStartMs)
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
    dismissedResumeVideoId.value = toValue(videoId)
    try {
      await services.player.seek(targetMs)
    } catch {
      // Player might not be attached yet; ignore cleanly.
    }
  }

  async function resumeFromHistory() {
    const id = toValue(videoId)
    const progress = historyStore.getProgress(id)
    dismissedResumeVideoId.value = id
    if (!progress || progress.positionMs <= 0) return
    await seekTo(progress.positionMs)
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
      },
      relation: detail.value.relation
        ? { ...detail.value.relation, following }
        : { liked: false, coined: 0, favorited: false, following },
    }
  }

  return {
    vm: computed(() => {
      const id = toValue(videoId)
      const progress = historyStore.getProgress(id)
      const hasDeepLinkStart = resolveRequestedStartMs() !== null || deepLinkOverriddenVideoId.value === id
      const resumePositionMs =
        settingsStore.showResumePrompt &&
        !hasDeepLinkStart &&
        progress &&
        progress.positionMs > 5_000 &&
        dismissedResumeVideoId.value !== id
          ? progress.positionMs
          : null
      const parts: VideoPartModel[] = detail.value?.parts ?? []
      const preferredPart = resolveTargetPart(parts)
      const activePartId =
        playerStore.session?.videoId === id
          ? playerStore.session.partId
          : (playPending.value || preferredPart?.partId || parts[0]?.partId || '')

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
        resumeLabel: resumePositionMs !== null ? formatTimestamp(resumePositionMs) : '',
        activePartId,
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
