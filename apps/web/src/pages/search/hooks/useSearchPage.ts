import { computed, getCurrentInstance, onActivated, onBeforeUnmount, onDeactivated, ref, watch } from 'vue'
import type { NativeServices } from '@/services/NativeServices'
import { useCatalogStore } from '@/stores/catalog'
import { useBlocklistStore } from '@/stores/blocklist'
import { useHistoryStore } from '@/stores/history'
import { useSettingsStore } from '@/stores/settings'
import { AppError, type SearchDuration, type SearchOrder, type SearchTab } from '@/types/app'
import type { SearchPageViewModel } from '@/pages/search/types'
import { buildVideoJumpRoute, parseBilibiliLiveInput, parseBilibiliVideoInput } from '@/utils/bilibiliUrl'

const SUGGEST_DEBOUNCE_MS = 200

export function useSearchPage(services: NativeServices, navigate: (path: string) => void) {
  const store = useCatalogStore()
  const historyStore = useHistoryStore()
  const blocklistStore = useBlocklistStore()
  const settingsStore = useSettingsStore()
  const query = ref(store.keyword)
  const suggestions = ref<string[]>([])
  const suggestOpen = ref(false)
  const activeSuggestionIndex = ref(-1)
  const quickJump = computed(() => parseBilibiliVideoInput(query.value))
  const liveQuickJump = computed(() => (quickJump.value ? null : parseBilibiliLiveInput(query.value)))
  const followPendingMid = ref('')
  const followError = ref('')
  const followRequiresLogin = ref(false)

  let suggestTimer = 0
  let suggestToken = 0
  let suggestDismissed = false
  let active = true

  let videoRequestVersion = 0
  let inFlightVideoKey = ''
  let userRequestVersion = 0
  let inFlightUserKey = ''

  function clearSuggestTimer() {
    window.clearTimeout(suggestTimer)
    suggestTimer = 0
  }

  function disconnect() {
    clearSuggestTimer()
  }

  function dismissSuggestions() {
    suggestDismissed = true
    suggestToken += 1
    clearSuggestTimer()
    suggestOpen.value = false
    activeSuggestionIndex.value = -1
  }

  function recordSearchHistory(keyword: string) {
    historyStore.addSearchHistory(keyword)
    void services.searchMeta.addHistory(keyword)
      .then((items) => { historyStore.setSearchHistory(items) })
      .catch(() => undefined)
  }

  function resolveEffectiveKeyword(explicit?: string): string {
    return (explicit ?? query.value).trim() || store.keyword.trim()
  }

  async function runVideos(append: boolean, explicitKeyword?: string) {
    const keyword = (explicitKeyword ?? query.value).trim()
    if (!keyword) return
    const cursor = append ? store.nextCursor : ''
    if (append && !cursor) return

    const requestKey = `${keyword}|${store.order}|${store.duration}|${cursor}`
    if (store.status === 'loading' && inFlightVideoKey === requestKey) return
    if (append && store.status === 'loading') return

    if (!append) {
      dismissSuggestions()
      recordSearchHistory(keyword)
    }

    const version = ++videoRequestVersion
    inFlightVideoKey = requestKey
    store.begin(keyword, append)

    try {
      const result = await services.catalog.search({
        keyword,
        cursor,
        ...(store.order !== 'totalrank' ? { order: store.order } : {}),
        ...(store.duration !== 0 ? { duration: store.duration } : {}),
      })
      if (version !== videoRequestVersion) return
      store.complete(result.videos, result.nextCursor, result.total, append)
    } catch (error) {
      if (version !== videoRequestVersion) return
      const appError = error instanceof AppError ? error : new AppError('UNEXPECTED_ERROR', false)
      store.fail(appError.code, appError.canRetry)
    } finally {
      if (version === videoRequestVersion) inFlightVideoKey = ''
    }
  }

  async function runUsers(append: boolean, explicitKeyword?: string) {
    const keyword = (explicitKeyword ?? query.value).trim()
    if (!keyword) return
    const cursor = append ? store.userNextCursor : ''
    if (append && !cursor) return

    const requestKey = `${keyword}|${cursor}`
    if (store.userStatus === 'loading' && inFlightUserKey === requestKey) return
    if (append && store.userStatus === 'loading') return

    if (!append) {
      dismissSuggestions()
      recordSearchHistory(keyword)
    }

    const page = cursor.startsWith('page-') ? Math.max(1, Number.parseInt(cursor.slice(5), 10) || 1) : 1
    const version = ++userRequestVersion
    inFlightUserKey = requestKey
    followError.value = ''
    followRequiresLogin.value = false
    store.beginUsers(keyword, append)

    try {
      const result = await services.catalog.searchUsers({ keyword, cursor: cursor || undefined, page })
      if (version !== userRequestVersion) return
      store.completeUsers(result.items, result.nextCursor, result.total, append)
    } catch (error) {
      if (version !== userRequestVersion) return
      const appError = error instanceof AppError ? error : new AppError('UNEXPECTED_ERROR', false)
      store.failUsers(appError.code, appError.canRetry)
    } finally {
      if (version === userRequestVersion) inFlightUserKey = ''
    }
  }

  function runActive(append: boolean) {
    return store.activeTab === 'user' ? runUsers(append) : runVideos(append)
  }

  function scheduleSuggest(raw: string) {
    clearSuggestTimer()
    const trimmed = raw.trim()
    if (!trimmed) {
      suggestToken += 1
      suggestions.value = []
      suggestOpen.value = false
      activeSuggestionIndex.value = -1
      return
    }
    const token = ++suggestToken
    suggestDismissed = false
    suggestTimer = window.setTimeout(async () => {
      try {
        const items = await services.searchMeta.suggest(trimmed)
        if (token !== suggestToken || query.value.trim() !== trimmed || suggestDismissed) return
        suggestions.value = items
        suggestOpen.value = items.length > 0
        activeSuggestionIndex.value = -1
      } catch {
        if (token !== suggestToken) return
        suggestions.value = []
        suggestOpen.value = false
      }
    }, SUGGEST_DEBOUNCE_MS)
  }

  const actions = {
    async loadMeta(force = false) {
      if (!force && !settingsStore.settings.showSearchDiscovery) return
      await Promise.all([
        services.searchMeta.history()
          .then((items) => { historyStore.setSearchHistory(items) })
          .catch(() => undefined),
        services.searchMeta.hot()
          .then((items) => { historyStore.setHotSearch(items) })
          .catch(() => undefined),
      ])
    },
    setQuery(value: string) {
      query.value = value
      activeSuggestionIndex.value = -1
      scheduleSuggest(value)
    },
    clearQuery() {
      query.value = ''
      suggestions.value = []
      dismissSuggestions()
      store.$patch({
        keyword: '',
        status: 'idle',
        videos: [],
        nextCursor: '',
        total: 0,
        errorCode: null,
        canRetry: false,
        userStatus: 'idle',
        users: [],
        userNextCursor: '',
        userTotal: 0,
        userErrorCode: null,
        userCanRetry: false,
        userKeyword: '',
      })
    },
    focusInput() {
      suggestDismissed = false
      if (query.value.trim() && suggestions.value.length > 0) {
        suggestOpen.value = true
      }
    },
    dismissSuggestions,
    moveSuggestion(delta: 1 | -1) {
      if (!suggestOpen.value || !suggestions.value.length) return
      const total = suggestions.value.length
      if (activeSuggestionIndex.value < 0) {
        activeSuggestionIndex.value = delta > 0 ? 0 : total - 1
      } else {
        activeSuggestionIndex.value = (activeSuggestionIndex.value + delta + total) % total
      }
    },
    selectKeyword(keyword: string) {
      const trimmed = keyword.trim()
      if (!trimmed) return Promise.resolve()
      query.value = trimmed
      dismissSuggestions()
      return runActive(false)
    },
    openQuickJump() {
      const parsed = quickJump.value
      if (!parsed) return
      dismissSuggestions()
      const routeTarget = buildVideoJumpRoute(parsed)
      const params = new URLSearchParams(routeTarget.query).toString()
      navigate(params ? `${routeTarget.path}?${params}` : routeTarget.path)
    },
    submitForm() {
      if (quickJump.value?.isUrl) {
        actions.openQuickJump()
        return Promise.resolve()
      }
      if (liveQuickJump.value?.isUrl) {
        dismissSuggestions()
        navigate(`/live/${liveQuickJump.value.roomId}`)
        return Promise.resolve()
      }
      if (suggestOpen.value && activeSuggestionIndex.value >= 0) {
        const chosen = suggestions.value[activeSuggestionIndex.value]
        if (chosen) return actions.selectKeyword(chosen)
      }
      return runActive(false)
    },
    setActiveTab(tab: SearchTab) {
      if (store.activeTab === tab) return Promise.resolve()
      store.setActiveTab(tab)
      followError.value = ''
      followRequiresLogin.value = false
      const keyword = resolveEffectiveKeyword()
      if (!keyword) return Promise.resolve()
      if (tab === 'user') {
        if (store.userKeyword !== keyword || store.userStatus === 'idle' || store.userStatus === 'error') {
          return runUsers(false, keyword)
        }
        return Promise.resolve()
      }
      const expectedSig = `${keyword}|${store.order}|${store.duration}`
      if (store.videoSignature !== expectedSig || store.status === 'idle' || store.status === 'error') {
        return runVideos(false, keyword)
      }
      return Promise.resolve()
    },
    setOrder(order: SearchOrder) {
      if (store.order === order) return Promise.resolve()
      store.setOrder(order)
      const keyword = resolveEffectiveKeyword()
      if (!keyword) return Promise.resolve()
      return runVideos(false, keyword)
    },
    setDuration(duration: SearchDuration) {
      if (store.duration === duration) return Promise.resolve()
      store.setDuration(duration)
      const keyword = resolveEffectiveKeyword()
      if (!keyword) return Promise.resolve()
      return runVideos(false, keyword)
    },
    resetFilters() {
      if (store.order === 'totalrank' && store.duration === 0) return Promise.resolve()
      store.resetFilters()
      const keyword = resolveEffectiveKeyword()
      if (!keyword) return Promise.resolve()
      return runVideos(false, keyword)
    },
    async toggleFollowUser(mid: string) {
      if (followPendingMid.value) return
      const target = store.users.find((user) => user.mid === mid)
      if (!target) return
      const previousFollowing = target.isFollowing
      const nextFollowing = !previousFollowing

      followPendingMid.value = mid
      followError.value = ''
      followRequiresLogin.value = false
      store.setUserFollowing(mid, nextFollowing, nextFollowing ? 1 : -1)

      try {
        const result = await services.catalog.interact({
          action: nextFollowing ? 'follow' : 'unfollow',
          targetMid: mid,
        })
        if (typeof result.following === 'boolean' && result.following !== nextFollowing) {
          store.setUserFollowing(mid, result.following)
        }
      } catch (error) {
        store.setUserFollowing(mid, previousFollowing, nextFollowing ? -1 : 1)
        const appError = error instanceof AppError ? error : new AppError('UNEXPECTED_ERROR', true)
        if (appError.code === 'AUTH_REQUIRED') {
          followRequiresLogin.value = true
          followError.value = '请先登录后再关注 UP 主'
        } else {
          followError.value = '关注操作失败，请重试。'
        }
      } finally {
        followPendingMid.value = ''
      }
    },
    async removeHistory(keyword: string) {
      const previous = [...historyStore.searchHistory]
      historyStore.removeSearchHistory(keyword)
      try {
        const items = await services.searchMeta.removeHistory(keyword)
        historyStore.setSearchHistory(items)
      } catch {
        historyStore.setSearchHistory(previous)
      }
    },
    async clearHistory() {
      if (!historyStore.searchHistory.length) return
      const previous = [...historyStore.searchHistory]
      historyStore.clearSearchHistory()
      try {
        const items = await services.searchMeta.clearHistory()
        historyStore.setSearchHistory(items)
      } catch {
        historyStore.setSearchHistory(previous)
      }
    },
    search: () => runActive(false),
    loadMore: () => {
      if (store.activeTab === 'user') {
        return store.userNextCursor ? runUsers(true) : Promise.resolve()
      }
      return store.nextCursor ? runVideos(true) : Promise.resolve()
    },
    openVideo(videoId: string) {
      navigate(`/video/${videoId}`)
    },
    openSpace(mid: string) {
      navigate(`/space/${encodeURIComponent(mid)}`)
    },
    goLogin() {
      navigate('/login')
    },
    retry: () => runActive(false),
  }

  if (getCurrentInstance()) {
    watch(
      () => settingsStore.settings.showSearchDiscovery,
      (enabled) => {
        if (enabled && active) void actions.loadMeta(true)
      },
    )
    onActivated(() => { active = true })
    onDeactivated(() => { active = false; disconnect(); dismissSuggestions() })
    onBeforeUnmount(disconnect)
  }

  const vm = computed<SearchPageViewModel>(() => ({
    query: query.value,
    quickJump: quickJump.value,
    activeTab: store.activeTab,
    order: store.order,
    duration: store.duration,
    hasActiveFilters: store.order !== 'totalrank' || store.duration !== 0,
    showSearchDiscovery: settingsStore.settings.showSearchDiscovery,
    status: store.status,
    videos: store.videos
      .filter((video) => !blocklistStore.isVideoBlocked(video))
      .map((video) => ({
      videoId: video.videoId,
      title: video.title,
      authorName: video.authorName,
      authorId: video.authorId ?? undefined,
      coverUrl: video.coverId,
      durationLabel: formatDuration(video.durationMs),
      playCountLabel: formatCount(video.plays),
      danmakuLabel: typeof video.danmakuCount === 'number' && video.danmakuCount > 0
        ? formatCount(video.danmakuCount)
        : undefined,
      rcmdReason: video.rcmdReason ?? undefined,
      tone: video.tone,
    })),
    totalLabel: store.total ? `${store.total} 个结果` : '',
    hasMore: Boolean(store.nextCursor),
    errorCode: store.errorCode,
    canRetry: store.canRetry,
    userStatus: store.userStatus,
    users: store.users
      .filter((user) => !blocklistStore.isUpBlocked(user.mid))
      .map((user) => ({
      mid: user.mid,
      name: user.name,
      avatarUrl: user.avatarId,
      initial: (user.name.trim()[0] ?? 'U').toUpperCase(),
      sign: user.sign.trim() || '暂无简介',
      level: user.level,
      fansLabel: formatCount(user.fans),
      videosLabel: formatCount(user.videos),
      officialDesc: user.officialDesc,
      isLive: user.isLive,
      isFollowing: user.isFollowing,
    })),
    userTotalLabel: store.userTotal ? `${store.userTotal} 位 UP 主` : '',
    userHasMore: Boolean(store.userNextCursor),
    userErrorCode: store.userErrorCode,
    userCanRetry: store.userCanRetry,
    followPendingMid: followPendingMid.value,
    followError: followError.value,
    followRequiresLogin: followRequiresLogin.value,
    searchHistory: historyStore.searchHistory,
    hotSearch: historyStore.hotSearch,
    suggestions: suggestions.value,
    suggestOpen: suggestOpen.value,
    activeSuggestionIndex: activeSuggestionIndex.value,
  }))

  return { vm, actions }
}

function formatDuration(value: number): string {
  const minutes = Math.floor(value / 60_000)
  return `${String(minutes).padStart(2, '0')}:${String(Math.floor(value % 60_000 / 1_000)).padStart(2, '0')}`
}

function formatCount(value: number): string {
  if (!Number.isFinite(value) || value < 0) return '0'
  if (value >= 100_000_000) return `${(value / 100_000_000).toFixed(1)}亿`
  if (value >= 10_000) return `${(value / 10_000).toFixed(1)}万`
  return String(Math.floor(value))
}
