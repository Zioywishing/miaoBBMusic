import { computed, getCurrentInstance, onBeforeUnmount, ref, watch } from 'vue'
import type {
  CloudHistoryBusiness,
  CloudHistoryFilterType,
  CloudHistoryGroupView,
  CloudHistoryVideoView,
  CloudHistoryViewModel,
} from '@/pages/history/types'
import type { NativeServices } from '@/services/NativeServices'
import { useAuthStore } from '@/stores/auth'
import { getCloudHistoryItemKey, useHistoryStore } from '@/stores/history'
import { useMediaStore } from '@/stores/media'
import { AppError } from '@/types/app'
import { humanizeAppError } from '@/utils/errorMessage'
import type { CloudHistoryItem } from '@/types/history'
import { groupHistoryByDate, normalizeHistoryTimestampMs } from '@/utils/historyGroups'

const PAGE_SIZE = 20
const RESUME_THRESHOLD_MS = 5_000
const SEARCH_DEBOUNCE_MS = 350
const NOTICE_DURATION_MS = 3_200
const ARTICLE_UNSUPPORTED_NOTICE = '专栏暂不支持在应用内直接播放，可在网页端阅读'
const ARTICLE_VIDEO_ID_RE = /^cv\d+$/i
const ARTICLE_KID_RE = /^article(?:[-_]|$)/i
const PLAYABLE_VIDEO_ID_RE = /^(?:BV[0-9A-Za-z]+|av\d+|ep\d+|ss\d+)$/i

function isAuthError(error: unknown): boolean {
  return error instanceof AppError && (error.code === 'AUTH_REQUIRED' || error.code === 'UNAUTHENTICATED')
}

function formatDuration(value: number): string {
  const totalSeconds = Math.max(0, Math.floor(value / 1_000))
  const hours = Math.floor(totalSeconds / 3_600)
  const minutes = Math.floor((totalSeconds % 3_600) / 60)
  const seconds = totalSeconds % 60
  if (hours > 0) {
    return `${hours}:${String(minutes).padStart(2, '0')}:${String(seconds).padStart(2, '0')}`
  }
  return `${String(minutes).padStart(2, '0')}:${String(seconds).padStart(2, '0')}`
}

function formatPositionLabel(positionMs: number, durationMs: number, finished: boolean): string {
  if (finished || (durationMs > 0 && positionMs >= durationMs - 1_500)) return '已看完'
  if (positionMs > 0) return `看到 ${formatDuration(positionMs)}`
  return '刚刚开始'
}

function formatWatchedTime(timestampMs: number, groupKey?: CloudHistoryGroupView['key']): string {
  if (!timestampMs) return ''
  const date = new Date(timestampMs)
  const hh = String(date.getHours()).padStart(2, '0')
  const mm = String(date.getMinutes()).padStart(2, '0')
  if (groupKey === 'today') return `${hh}:${mm}`
  if (groupKey === 'yesterday') return `昨天 ${hh}:${mm}`
  const month = String(date.getMonth() + 1).padStart(2, '0')
  const day = String(date.getDate()).padStart(2, '0')
  return `${month}-${day}`
}

function resolveBusiness(item: CloudHistoryItem): CloudHistoryBusiness {
  if (item.business === 'pgc' || item.business === 'live' || item.business === 'archive') {
    return item.business
  }
  return 'archive'
}

function isArticleHistoryItem(item: {
  business?: string | null
  videoId?: string | null
  kid?: string | null
  key?: string | null
  badge?: string | null
}): boolean {
  const rawBusiness = String(item.business ?? '').trim().toLowerCase()
  if (rawBusiness === 'article' || rawBusiness === 'article-list') return true
  const videoId = String(item.videoId ?? '').trim()
  if (ARTICLE_VIDEO_ID_RE.test(videoId)) return true
  const kid = String(item.kid ?? item.key ?? '').trim()
  if (ARTICLE_KID_RE.test(kid)) return true
  if (item.badge?.trim() === '专栏' && !PLAYABLE_VIDEO_ID_RE.test(videoId)) return true
  return false
}

function resolveLiveRoomId(item: Pick<CloudHistoryItem, 'roomId' | 'videoId' | 'kid'>): number | null {
  if (typeof item.roomId === 'number' && Number.isFinite(item.roomId) && item.roomId > 0) {
    return Math.floor(item.roomId)
  }
  const fromVideo = /^live_(\d+)$/.exec(item.videoId.trim())
  if (fromVideo) return Number.parseInt(fromVideo[1]!, 10)
  const fromKid = /^live_(\d+)$/.exec((item.kid ?? '').trim())
  if (fromKid) return Number.parseInt(fromKid[1]!, 10)
  return null
}

function toCloudHistoryVideoView(
  item: CloudHistoryItem,
  groupKey?: CloudHistoryGroupView['key'],
): CloudHistoryVideoView {
  const business = resolveBusiness(item)
  const isArticle = isArticleHistoryItem(item)
  const key = getCloudHistoryItemKey(item)
  const ts = normalizeHistoryTimestampMs(item.watchedAt)
  const progressPercent =
    isArticle || business === 'live'
      ? 0
      : item.finished
        ? 100
        : Math.min(100, Math.max(0, Math.round(item.progressPercent)))
  const roomId = business === 'live' ? resolveLiveRoomId(item) : (item.roomId ?? null)
  const epId = typeof item.epId === 'number' && item.epId > 0 ? item.epId : null
  const seasonId = typeof item.seasonId === 'number' && item.seasonId > 0 ? item.seasonId : null
  const badge = item.badge?.trim() || (isArticle ? '专栏' : null)
  const showTitle = item.showTitle?.trim() || null
  const pgcParts = [badge, showTitle].filter(Boolean)
  const pgcSubtitle = business === 'pgc' ? (pgcParts.join(' · ') || item.authorName) : ''

  return {
    key,
    kid: key,
    business,
    videoId: item.videoId,
    aid: item.aid,
    partId: item.partId,
    title: item.title,
    authorName: item.authorName,
    authorId: item.authorId ?? undefined,
    coverUrl: item.coverId,
    durationLabel: isArticle || business === 'live' ? '' : (item.durationMs > 0 ? formatDuration(item.durationMs) : ''),
    progressPercent,
    finished: isArticle || business === 'live' ? false : item.finished,
    positionLabel: isArticle ? '专栏文章' : business === 'live' ? '' : formatPositionLabel(item.positionMs, item.durationMs, item.finished),
    watchedTimeLabel: formatWatchedTime(ts, groupKey),
    epId,
    seasonId,
    roomId,
    liveStatus: typeof item.liveStatus === 'number' ? item.liveStatus : null,
    badge,
    showTitle,
    pgcSubtitle,
  }
}

export function useCloudHistoryPage(services: NativeServices, navigate: (path: string) => void) {
  const authStore = useAuthStore()
  const historyStore = useHistoryStore()
  const mediaStore = useMediaStore()

  const refreshing = ref(false)
  const removingId = ref('')
  const actionError = ref<string | null>(null)
  const searchInput = ref(historyStore.cloudSearchQuery)
  const shadowPending = ref(false)
  const clearDialogOpen = ref(false)
  const clearing = ref(false)
  const clearError = ref<string | null>(null)
  const notice = ref('')

  let inFlight = false
  let requestToken = 0
  let searchInFlight = false
  let searchToken = 0
  let shadowRequestToken = 0
  let loadedCursorType: CloudHistoryFilterType | null =
    historyStore.cloudStatus === 'ready' || historyStore.cloudStatus === 'empty'
      ? historyStore.cloudType
      : null
  let searchDebounceTimer: ReturnType<typeof setTimeout> | null = null
  let noticeTimer: ReturnType<typeof setTimeout> | null = null

  function clearSearchTimer() {
    if (searchDebounceTimer !== null) {
      clearTimeout(searchDebounceTimer)
      searchDebounceTimer = null
    }
  }

  function clearNotice() {
    notice.value = ''
    if (noticeTimer !== null) {
      clearTimeout(noticeTimer)
      noticeTimer = null
    }
  }

  function showNotice(text: string) {
    notice.value = text
    if (noticeTimer !== null) clearTimeout(noticeTimer)
    noticeTimer = setTimeout(() => {
      notice.value = ''
      noticeTimer = null
    }, NOTICE_DURATION_MS)
  }

  function cleanupTimers() {
    clearSearchTimer()
    if (noticeTimer !== null) {
      clearTimeout(noticeTimer)
      noticeTimer = null
    }
  }

  if (getCurrentInstance()) {
    onBeforeUnmount(cleanupTimers)
  }

  async function loadShadowStatus() {
    if (authStore.status !== 'authenticated' || historyStore.cloudShadowLoaded) return
    if (typeof services.history.cloudShadowGet !== 'function') return
    const token = ++shadowRequestToken
    try {
      const result = await services.history.cloudShadowGet()
      if (token !== shadowRequestToken) return
      historyStore.setCloudShadow(Boolean(result.paused))
    } catch {
      // Non-fatal: keep main cloud history usable if shadow status fails
    }
  }

  async function requestPage(mode: 'initial' | 'refresh' | 'append', force = false) {
    if (authStore.status !== 'authenticated') {
      historyStore.resetCloudHistory()
      loadedCursorType = null
      return
    }
    if (inFlight && mode !== 'refresh' && !force) return
    if (
      mode === 'initial'
      && !force
      && loadedCursorType === historyStore.cloudType
      && (historyStore.cloudStatus === 'ready' || historyStore.cloudStatus === 'empty')
    ) {
      void loadShadowStatus()
      return
    }
    if (mode === 'append' && !historyStore.cloudHasMore) return

    inFlight = true
    const token = ++requestToken
    const activeType = historyStore.cloudType
    actionError.value = null

    if (mode === 'refresh') {
      if (historyStore.cloudItems.length > 0) {
        refreshing.value = true
      } else {
        historyStore.beginCloudHistory(false)
      }
    } else if (mode === 'append') {
      historyStore.beginCloudHistory(true)
    } else {
      historyStore.beginCloudHistory(false)
    }

    if (mode !== 'append') {
      void loadShadowStatus()
    }

    try {
      const requestPayload: Parameters<NativeServices['history']['cloudList']>[0] = {
        pageSize: PAGE_SIZE,
      }
      if (activeType !== 'all') {
        requestPayload.type = activeType
      }
      if (mode === 'append') {
        requestPayload.max = historyStore.cloudMax
        requestPayload.viewAt = historyStore.cloudViewAt
        if (historyStore.cloudCursorBusiness) {
          requestPayload.cursorBusiness = historyStore.cloudCursorBusiness
        }
      }

      const page = await services.history.cloudList(requestPayload)
      if (token !== requestToken) return
      historyStore.completeCloudHistory(page, mode === 'append')
      loadedCursorType = activeType
    } catch (error) {
      if (token !== requestToken) return
      if (isAuthError(error)) {
        historyStore.failCloudHistory('登录状态已失效，请重新登录 B 站账号。', true)
      } else if (mode === 'refresh' && historyStore.cloudItems.length > 0) {
        actionError.value = humanizeAppError(error, '云端历史刷新失败，请稍后重试。')
      } else {
        historyStore.failCloudHistory(
          humanizeAppError(error, '云端观看历史加载失败，请稍后重试。'),
          false,
        )
      }
    } finally {
      if (token === requestToken) {
        inFlight = false
        refreshing.value = false
      }
    }
  }

  async function requestSearch(keyword: string, mode: 'initial' | 'refresh' | 'append') {
    if (authStore.status !== 'authenticated') {
      historyStore.resetCloudHistory()
      return
    }
    const trimmed = keyword.trim()
    if (!trimmed) {
      historyStore.clearCloudSearch()
      return
    }
    if (mode === 'append' && (searchInFlight || !historyStore.cloudSearchHasMore)) return

    searchInFlight = true
    const token = ++searchToken
    const nextPage = mode === 'append' ? Math.max(1, historyStore.cloudSearchPage) + 1 : 1
    actionError.value = null

    if (mode === 'refresh' && historyStore.cloudSearchItems.length > 0) {
      refreshing.value = true
    } else {
      historyStore.beginCloudSearch(trimmed, mode === 'append')
    }

    try {
      const page = await services.history.cloudSearch({
        keyword: trimmed,
        business: historyStore.cloudType,
        page: nextPage,
        pageSize: PAGE_SIZE,
      })
      if (token !== searchToken) return
      historyStore.completeCloudSearch(page, mode === 'append')
    } catch (error) {
      if (token !== searchToken) return
      if (isAuthError(error)) {
        historyStore.failCloudSearch('登录状态已失效，请重新登录 B 站账号。', true)
      } else if (mode === 'refresh' && historyStore.cloudSearchItems.length > 0) {
        actionError.value = humanizeAppError(error, '搜索刷新失败，请稍后重试。')
      } else {
        historyStore.failCloudSearch(
          humanizeAppError(error, '云端历史搜索失败，请稍后重试。'),
          false,
        )
      }
    } finally {
      if (token === searchToken) {
        searchInFlight = false
        refreshing.value = false
      }
    }
  }

  function findStoredItem(keyOrVideoId: string): CloudHistoryItem | undefined {
    return (
      historyStore.cloudItems.find(
        (entry) => getCloudHistoryItemKey(entry) === keyOrVideoId || entry.videoId === keyOrVideoId,
      )
      ?? historyStore.cloudSearchItems.find(
        (entry) => getCloudHistoryItemKey(entry) === keyOrVideoId || entry.videoId === keyOrVideoId,
      )
    )
  }

  function openStoredItem(item: CloudHistoryItem) {
    if (isArticleHistoryItem(item)) {
      showNotice(ARTICLE_UNSUPPORTED_NOTICE)
      return
    }
    const business = resolveBusiness(item)
    if (business === 'live') {
      const roomId = resolveLiveRoomId(item)
      if (roomId) {
        navigate(`/live/${encodeURIComponent(String(roomId))}`)
      }
      return
    }

    if (business === 'pgc') {
      const targetId =
        typeof item.epId === 'number' && item.epId > 0
          ? `ep${item.epId}`
          : typeof item.seasonId === 'number' && item.seasonId > 0
            ? `ss${item.seasonId}`
            : item.videoId
      mediaStore.remember({
        mediaKey: targetId,
        title: item.title,
        authorName: item.authorName,
        coverUrl: item.coverId,
      })
      if (item.videoId && item.videoId !== targetId) {
        mediaStore.remember({
          mediaKey: item.videoId,
          title: item.title,
          authorName: item.authorName,
          coverUrl: item.coverId,
        })
      }
      if (item.positionMs > RESUME_THRESHOLD_MS && !item.finished) {
        historyStore.setCloudResumeHint(targetId, {
          partId: item.partId ?? targetId,
          positionMs: item.positionMs,
        })
      }
      navigate(`/video/${encodeURIComponent(targetId)}`)
      return
    }

    mediaStore.remember({
      mediaKey: item.videoId,
      title: item.title,
      authorName: item.authorName,
      coverUrl: item.coverId,
    })
    if (item.positionMs > RESUME_THRESHOLD_MS && !item.finished) {
      historyStore.setCloudResumeHint(item.videoId, {
        partId: item.partId,
        positionMs: item.positionMs,
      })
    }
    navigate(`/video/${encodeURIComponent(item.videoId)}`)
  }

  watch(
    () => authStore.status,
    (status) => {
      if (status !== 'authenticated') {
        clearSearchTimer()
        ++requestToken
        ++searchToken
        ++shadowRequestToken
        inFlight = false
        searchInFlight = false
        loadedCursorType = null
        searchInput.value = ''
        clearDialogOpen.value = false
        clearError.value = null
        actionError.value = null
        historyStore.resetCloudHistory()
      }
    },
  )

  const actions = {
    async load() {
      if (searchInput.value.trim()) {
        await requestSearch(searchInput.value.trim(), 'initial')
        return
      }
      await requestPage('initial')
    },
    async refresh() {
      if (searchInput.value.trim()) {
        await requestSearch(searchInput.value.trim(), 'refresh')
        return
      }
      await requestPage('refresh')
    },
    async loadMore() {
      if (searchInput.value.trim()) {
        await requestSearch(searchInput.value.trim(), 'append')
        return
      }
      await requestPage('append')
    },
    async retry() {
      if (searchInput.value.trim()) {
        await requestSearch(searchInput.value.trim(), 'initial')
        return
      }
      await requestPage('initial', true)
    },
    goLogin() {
      navigate('/login')
    },
    async setFilterType(nextType: CloudHistoryFilterType) {
      if (nextType === historyStore.cloudType) return
      clearSearchTimer()
      historyStore.setCloudType(nextType)
      actionError.value = null
      if (searchInput.value.trim()) {
        await requestSearch(searchInput.value.trim(), 'initial')
        return
      }
      await requestPage('initial', true)
    },
    setSearchQuery(value: string) {
      searchInput.value = value
      actionError.value = null
      clearSearchTimer()
      const trimmed = value.trim()
      if (!trimmed) {
        ++searchToken
        searchInFlight = false
        historyStore.clearCloudSearch()
        if (loadedCursorType !== historyStore.cloudType && authStore.status === 'authenticated') {
          void requestPage('initial', true)
        }
        return
      }
      searchDebounceTimer = setTimeout(() => {
        searchDebounceTimer = null
        void requestSearch(trimmed, 'initial')
      }, SEARCH_DEBOUNCE_MS)
    },
    async submitSearch(explicitValue?: string) {
      clearSearchTimer()
      if (typeof explicitValue === 'string') {
        searchInput.value = explicitValue
      }
      const trimmed = searchInput.value.trim()
      if (!trimmed) {
        actions.clearSearch()
        return
      }
      await requestSearch(trimmed, 'initial')
    },
    clearSearch() {
      clearSearchTimer()
      searchInput.value = ''
      ++searchToken
      searchInFlight = false
      actionError.value = null
      historyStore.clearCloudSearch()
      if (loadedCursorType !== historyStore.cloudType && authStore.status === 'authenticated') {
        void requestPage('initial', true)
      }
    },
    openItem(
      item: Omit<Pick<CloudHistoryVideoView, 'key' | 'videoId' | 'business' | 'epId' | 'seasonId' | 'roomId'>, 'business'> & {
        business?: CloudHistoryBusiness | 'article' | string
        kid?: string
        badge?: string | null
      },
    ) {
      if (isArticleHistoryItem(item)) {
        showNotice(ARTICLE_UNSUPPORTED_NOTICE)
        return
      }
      const stored = findStoredItem(item.key) ?? findStoredItem(item.videoId)
      if (stored) {
        openStoredItem(stored)
        return
      }
      if (item.business === 'live' && item.roomId) {
        navigate(`/live/${encodeURIComponent(String(item.roomId))}`)
        return
      }
      if (item.business === 'pgc') {
        const targetId = item.epId ? `ep${item.epId}` : item.seasonId ? `ss${item.seasonId}` : item.videoId
        navigate(`/video/${encodeURIComponent(targetId)}`)
        return
      }
      navigate(`/video/${encodeURIComponent(item.videoId)}`)
    },
    openVideo(videoId: string) {
      const stored = findStoredItem(videoId)
      if (stored) {
        openStoredItem(stored)
        return
      }
      const trimmed = videoId.trim()
      if (ARTICLE_VIDEO_ID_RE.test(trimmed) || ARTICLE_KID_RE.test(trimmed)) {
        showNotice(ARTICLE_UNSUPPORTED_NOTICE)
        return
      }
      navigate(`/video/${encodeURIComponent(videoId)}`)
    },
    async remove(keyOrVideoId: string) {
      if (removingId.value) return
      const target = findStoredItem(keyOrVideoId)
      if (!target) return
      const key = getCloudHistoryItemKey(target)

      removingId.value = key
      actionError.value = null
      const rollback = historyStore.removeCloudHistoryItem(key)

      try {
        const business = resolveBusiness(target)
        const payload: { kid?: string; videoId?: string; aid?: number } = {
          kid: key,
        }
        if (target.aid > 0) {
          payload.aid = target.aid
        }
        if (business !== 'live' && !isArticleHistoryItem(target)) {
          payload.videoId = target.videoId
        }
        await services.history.cloudRemove(payload)
      } catch (error) {
        if (rollback) {
          historyStore.restoreCloudHistoryItem(rollback)
        }
        actionError.value = humanizeAppError(error, '删除云端历史失败，请重试。')
      } finally {
        removingId.value = ''
      }
    },
    async toggleShadow(paused?: boolean) {
      if (shadowPending.value || authStore.status !== 'authenticated') return
      const previous = historyStore.cloudShadowPaused
      const next = typeof paused === 'boolean' ? paused : !previous
      shadowPending.value = true
      actionError.value = null
      historyStore.setCloudShadow(next)

      try {
        const result = await services.history.cloudShadowSet({ paused: next })
        const isPaused = Boolean(result.paused)
        historyStore.setCloudShadow(isPaused)
        if (isPaused) {
          clearNotice()
        } else {
          showNotice('已恢复记录 B 站云端观看历史')
        }
      } catch (error) {
        historyStore.setCloudShadow(previous)
        if (isAuthError(error)) {
          historyStore.failCloudHistory('登录状态已失效，请重新登录 B 站账号。', true)
        } else {
          actionError.value = humanizeAppError(error, '更新云端历史记录状态失败，请重试。')
        }
      } finally {
        shadowPending.value = false
      }
    },
    openClearDialog() {
      clearError.value = null
      clearDialogOpen.value = true
    },
    closeClearDialog() {
      if (clearing.value) return
      clearDialogOpen.value = false
      clearError.value = null
    },
    async confirmClear() {
      if (clearing.value || authStore.status !== 'authenticated') return
      clearing.value = true
      clearError.value = null
      actionError.value = null

      try {
        await services.history.cloudClear()
        historyStore.clearCloudHistory()
        clearDialogOpen.value = false
        showNotice('已清空云端观看历史')
      } catch (error) {
        if (isAuthError(error)) {
          clearDialogOpen.value = false
          historyStore.failCloudHistory('登录状态已失效，请重新登录 B 站账号。', true)
        } else {
          clearError.value = humanizeAppError(error, '清空云端历史失败，请重试。')
        }
      } finally {
        clearing.value = false
      }
    },
    deactivate() {
      cleanupTimers()
      if (!clearing.value) {
        clearDialogOpen.value = false
        clearError.value = null
      }
    },
  }

  const vm = computed<CloudHistoryViewModel>(() => {
    const loggedIn = authStore.status === 'authenticated' && !historyStore.cloudAuthRequired
    const sorted = [...historyStore.cloudItems].sort(
      (a, b) => normalizeHistoryTimestampMs(b.watchedAt) - normalizeHistoryTimestampMs(a.watchedAt),
    )

    const groups: CloudHistoryGroupView[] = groupHistoryByDate(
      sorted,
      (item) => normalizeHistoryTimestampMs(item.watchedAt),
    ).map((group) => ({
      key: group.key,
      label: group.label,
      items: group.items.map((item) => toCloudHistoryVideoView(item, group.key)),
    }))

    const trimmedQuery = searchInput.value.trim()
    const isSearchMode = trimmedQuery.length > 0
    const searchItems = historyStore.cloudSearchItems.map((item) => toCloudHistoryVideoView(item))

    return {
      loggedIn,
      status: loggedIn ? historyStore.cloudStatus : 'idle',
      filterType: historyStore.cloudType,
      groups,
      totalCount: sorted.length,
      hasMore: historyStore.cloudHasMore,
      loadingMore: historyStore.cloudLoadingMore,
      refreshing: refreshing.value,
      removingId: removingId.value,
      errorMessage: actionError.value ?? historyStore.cloudError,
      authExpired: historyStore.cloudAuthRequired,
      searchQuery: searchInput.value,
      activeSearchKeyword: historyStore.cloudSearchQuery || trimmedQuery,
      isSearchMode,
      searchStatus: loggedIn ? historyStore.cloudSearchStatus : 'idle',
      searchItems,
      searchHasMore: historyStore.cloudSearchHasMore,
      searchLoadingMore: historyStore.cloudSearchLoadingMore,
      searchError: historyStore.cloudSearchError,
      shadowPaused: historyStore.cloudShadowPaused,
      shadowPending: shadowPending.value,
      clearDialogOpen: clearDialogOpen.value,
      clearing: clearing.value,
      clearError: clearError.value,
      notice: notice.value,
    }
  })

  return { vm, actions }
}
