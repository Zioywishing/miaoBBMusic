import { computed, getCurrentInstance, onActivated, onBeforeUnmount, onDeactivated, ref, watch } from 'vue'
import type { NativeServices } from '@/services/NativeServices'
import { useBlocklistStore } from '@/stores/blocklist'
import { useCatalogStore, type SearchPgcTab } from '@/stores/catalog'
import { useHistoryStore } from '@/stores/history'
import { useMediaStore } from '@/stores/media'
import { useSettingsStore } from '@/stores/settings'
import {
  AppError,
  SEARCH_VIDEO_TIDS,
  type SearchDuration,
  type SearchOrder,
  type SearchPubtimeRange,
  type SearchPgcItem,
  type SearchPgcType,
  type SearchTab,
  type SearchTid,
  type SearchUserOrder,
  type SearchUserType,
} from '@/types/app'
import { humanizeAppError } from '@/utils/errorMessage'
import type { SearchLiveCardView, SearchPageViewModel, SearchPgcCardView } from '@/pages/search/types'
import {
  buildResolvedLinkRoute,
  buildVideoJumpRoute,
  parseBilibiliLiveInput,
  parseBilibiliShortLinkInput,
  parseBilibiliVideoInput,
} from '@/utils/bilibiliUrl'

const SUGGEST_DEBOUNCE_MS = 200
const SEARCH_TID_SET = new Set<number>(SEARCH_VIDEO_TIDS.map((item) => item.id))

export function normalizeSearchPubtimeRange(raw: unknown): SearchPubtimeRange {
  if (typeof raw === 'string') {
    const trimmed = raw.trim()
    if (trimmed === '1d' || trimmed === '7d' || trimmed === '180d') {
      return trimmed
    }
  }
  return 'all'
}

export function normalizeSearchTid(raw: unknown): SearchTid {
  if (typeof raw === 'number' && Number.isInteger(raw) && SEARCH_TID_SET.has(raw)) {
    return raw as SearchTid
  }
  if (typeof raw === 'string') {
    const trimmed = raw.trim()
    if (/^\d+$/.test(trimmed)) {
      const parsed = Number.parseInt(trimmed, 10)
      if (SEARCH_TID_SET.has(parsed)) return parsed as SearchTid
    }
  }
  return 0
}

export function normalizeSearchUserOrder(raw: unknown): SearchUserOrder {
  if (typeof raw === 'string') {
    const trimmed = raw.trim()
    if (trimmed === 'fans' || trimmed === 'level') {
      return trimmed
    }
  }
  return 'default'
}

export function normalizeSearchUserType(raw: unknown): SearchUserType {
  if (typeof raw === 'number' && Number.isInteger(raw)) {
    if (raw === 1 || raw === 2 || raw === 3) return raw
    return 0
  }
  if (typeof raw === 'string') {
    const trimmed = raw.trim()
    if (trimmed === '1') return 1
    if (trimmed === '2') return 2
    if (trimmed === '3') return 3
  }
  return 0
}

function toSearchPgcType(tab: SearchPgcTab): SearchPgcType {
  return tab === 'ft' ? 'media_ft' : 'media_bangumi'
}

function formatPgcYear(pubtime: number): string {
  if (!Number.isFinite(pubtime) || pubtime <= 0) return ''
  const year = new Date(pubtime * 1_000).getUTCFullYear()
  return year >= 1900 && year <= 2100 ? String(year) : ''
}

function formatPgcMetaLine(item: SearchPgcItem): string {
  const styles = item.styles
    .map((entry) => entry.trim())
    .filter(Boolean)
    .slice(0, 2)
    .join('/')
  return [
    item.seasonTypeName.trim(),
    formatPgcYear(item.pubtime),
    item.areas.trim(),
    styles,
  ]
    .filter(Boolean)
    .join(' · ')
}

function mapPgcCard(item: SearchPgcItem): SearchPgcCardView {
  const indexShow = item.indexShow.trim() || (item.epCount > 0 ? `共 ${item.epCount} 集` : '')
  return {
    seasonId: item.seasonId,
    title: item.title,
    coverUrl: item.coverId,
    metaLine: formatPgcMetaLine(item),
    indexShow,
    score: item.score && item.score.trim() ? item.score.trim() : null,
    desc: item.desc.trim(),
    badge: item.badge && item.badge.trim() ? item.badge.trim() : null,
  }
}

export function useSearchPage(services: NativeServices, navigate: (path: string) => void) {
  const store = useCatalogStore()
  const historyStore = useHistoryStore()
  const blocklistStore = useBlocklistStore()
  const settingsStore = useSettingsStore()
  const mediaStore = useMediaStore()

  const query = ref(store.keyword)
  const suggestions = ref<string[]>([])
  const suggestOpen = ref(false)
  const activeSuggestionIndex = ref(-1)
  const quickJump = computed(() => parseBilibiliVideoInput(query.value))
  const liveQuickJump = computed(() => (quickJump.value ? null : parseBilibiliLiveInput(query.value)))
  const shortLink = computed(() => (quickJump.value || liveQuickJump.value ? null : parseBilibiliShortLinkInput(query.value)))
  const shortLinkResolving = ref(false)
  const shortLinkError = ref('')
  const shortLinkCanRetry = ref(false)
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
  const pgcRequestVersion: Record<SearchPgcTab, number> = { bangumi: 0, ft: 0 }
  const inFlightPgcKey: Record<SearchPgcTab, string> = { bangumi: '', ft: '' }
  let liveRequestVersion = 0
  let inFlightLiveKey = ''
  let shortLinkToken = 0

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

  function resetShortLinkState() {
    shortLinkToken += 1
    shortLinkResolving.value = false
    shortLinkError.value = ''
    shortLinkCanRetry.value = false
  }

  function resolveEffectiveKeyword(): string {
    return query.value.trim() || store.keyword.trim()
  }

  function recordSearchHistory(keyword: string) {
    const trimmed = keyword.trim()
    if (!trimmed) return
    historyStore.addSearchHistory(trimmed)
    void services.searchMeta.addHistory(trimmed)
      .then((items) => { historyStore.setSearchHistory(items) })
      .catch(() => undefined)
  }

  async function runVideos(append: boolean, explicitKeyword?: string) {
    const keyword = (explicitKeyword ?? query.value).trim()
    if (!keyword) return
    const cursor = append ? store.nextCursor : ''
    if (append && !cursor) return

    const requestKey = `${keyword}|${store.order}|${store.duration}|${store.tid}|${store.pubtimeRange}|${cursor}`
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
        ...(store.tid !== 0 ? { tid: store.tid } : {}),
        ...(store.pubtimeRange !== 'all' ? { pubtimeRange: store.pubtimeRange } : {}),
      })
      if (version !== videoRequestVersion) return
      store.complete(result.videos, result.nextCursor, result.total, append)
    } catch (error) {
      if (version !== videoRequestVersion) return
      const appError = error instanceof AppError ? error : new AppError('UNEXPECTED_ERROR', true)
      store.fail(appError.code, appError.canRetry || appError.code === 'UNEXPECTED_ERROR' || appError.code === 'NETWORK_ERROR')
    } finally {
      if (version === videoRequestVersion) inFlightVideoKey = ''
    }
  }

  async function runUsers(append: boolean, explicitKeyword?: string) {
    const keyword = (explicitKeyword ?? query.value).trim()
    if (!keyword) return
    const cursor = append ? store.userNextCursor : ''
    if (append && !cursor) return

    const userOrder = store.userOrder
    const userType = store.userType
    const page = cursor.startsWith('page-') ? Math.max(1, Number.parseInt(cursor.slice(5), 10) || 1) : 1
    const requestKey = `${keyword}|${userOrder}|${userType}|${cursor || `page-${page}`}`
    if (store.userStatus === 'loading' && inFlightUserKey === requestKey) return
    if (append && store.userStatus === 'loading') return

    if (!append) {
      dismissSuggestions()
      recordSearchHistory(keyword)
    }

    const version = ++userRequestVersion
    inFlightUserKey = requestKey
    followError.value = ''
    followRequiresLogin.value = false
    store.beginUsers(keyword, append)

    try {
      const result = await services.catalog.searchUsers({
        keyword,
        cursor: cursor || undefined,
        page,
        ...(userOrder !== 'default' ? { order: userOrder } : {}),
        ...(userType !== 0 ? { userType } : {}),
      })
      if (version !== userRequestVersion) return
      store.completeUsers(result.items, result.nextCursor, result.total, append)
    } catch (error) {
      if (version !== userRequestVersion) return
      const appError = error instanceof AppError ? error : new AppError('UNEXPECTED_ERROR', true)
      store.failUsers(appError.code, appError.canRetry || appError.code === 'UNEXPECTED_ERROR' || appError.code === 'NETWORK_ERROR')
    } finally {
      if (version === userRequestVersion) inFlightUserKey = ''
    }
  }

  async function runPgc(tab: SearchPgcTab, append: boolean, explicitKeyword?: string) {
    const keyword = (explicitKeyword ?? query.value).trim()
    if (!keyword) return
    const bucket = store.pgcBuckets[tab]
    if (append && !bucket.hasMore) return

    const nextPage = append ? Math.max(1, bucket.page) + 1 : 1
    const requestKey = `${tab}|${keyword}|${nextPage}`
    if (bucket.status === 'loading' && inFlightPgcKey[tab] === requestKey) return
    if (append && bucket.status === 'loading') return

    if (!append) {
      dismissSuggestions()
      recordSearchHistory(keyword)
    }

    const version = ++pgcRequestVersion[tab]
    inFlightPgcKey[tab] = requestKey
    store.beginPgc(tab, keyword, append)

    try {
      const result = await services.catalog.searchPgc({
        keyword,
        searchType: toSearchPgcType(tab),
        page: nextPage,
      })
      if (version !== pgcRequestVersion[tab]) return
      store.completePgc(tab, result.items, result.page, result.total, result.hasMore, append)
    } catch (error) {
      if (version !== pgcRequestVersion[tab]) return
      const appError = error instanceof AppError ? error : new AppError('UNEXPECTED_ERROR', true)
      store.failPgc(tab, appError.code, appError.canRetry || appError.code === 'UNEXPECTED_ERROR' || appError.code === 'NETWORK_ERROR')
    } finally {
      if (version === pgcRequestVersion[tab]) inFlightPgcKey[tab] = ''
    }
  }

  async function runLive(append: boolean, explicitKeyword?: string) {
    const keyword = (explicitKeyword ?? query.value).trim()
    if (!keyword) return
    const bucket = store.liveSearch
    if (append && !bucket.hasMore) return

    const nextPage = append ? Math.max(1, bucket.page) + 1 : 1
    const requestKey = `${keyword}|${nextPage}`
    if (bucket.status === 'loading' && inFlightLiveKey === requestKey) return
    if (append && bucket.status === 'loading') return

    if (!append) {
      dismissSuggestions()
      recordSearchHistory(keyword)
    }

    const version = ++liveRequestVersion
    inFlightLiveKey = requestKey
    store.beginLiveSearch(keyword, append)

    try {
      const result = await services.catalog.searchLive({ keyword, page: nextPage })
      if (version !== liveRequestVersion) return
      store.completeLiveSearch(result.items, result.page, result.total, result.hasMore, append)
    } catch (error) {
      if (version !== liveRequestVersion) return
      const appError = error instanceof AppError ? error : new AppError('UNEXPECTED_ERROR', true)
      store.failLiveSearch(appError.code, appError.canRetry || appError.code === 'UNEXPECTED_ERROR' || appError.code === 'NETWORK_ERROR')
    } finally {
      if (version === liveRequestVersion) inFlightLiveKey = ''
    }
  }

  function runActive(append: boolean) {
    if (store.activeTab === 'user') return runUsers(append)
    if (store.activeTab === 'bangumi') return runPgc('bangumi', append)
    if (store.activeTab === 'ft') return runPgc('ft', append)
    if (store.activeTab === 'live') return runLive(append)
    return runVideos(append)
  }

  function scheduleSuggest(raw: string) {
    clearSuggestTimer()
    const trimmed = raw.trim()
    if (!trimmed || parseBilibiliVideoInput(trimmed) || parseBilibiliLiveInput(trimmed) || parseBilibiliShortLinkInput(trimmed)) {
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
      resetShortLinkState()
      scheduleSuggest(value)
    },
    clearQuery() {
      query.value = ''
      suggestions.value = []
      dismissSuggestions()
      resetShortLinkState()
      store.$patch({
        keyword: '',
        status: 'idle',
        videos: [],
        nextCursor: '',
        total: 0,
        errorCode: null,
        canRetry: false,
        userOrder: 'default',
        userType: 0,
        userStatus: 'idle',
        users: [],
        userNextCursor: '',
        userTotal: 0,
        userErrorCode: null,
        userCanRetry: false,
        userKeyword: '',
        userSignature: '',
      })
      userRequestVersion += 1
      inFlightUserKey = ''
      store.resetPgcBuckets()
      liveRequestVersion += 1
      inFlightLiveKey = ''
      store.clearLiveSearch()
    },
    focusInput() {
      suggestDismissed = false
      if (
        query.value.trim()
        && suggestions.value.length > 0
        && !quickJump.value
        && !liveQuickJump.value
        && !shortLink.value
      ) {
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
      resetShortLinkState()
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
    openLiveQuickJump() {
      const parsed = liveQuickJump.value
      if (!parsed) return
      dismissSuggestions()
      navigate(`/live/${parsed.roomId}`)
    },
    async resolveShortLink() {
      const parsed = shortLink.value
      if (!parsed || shortLinkResolving.value) return
      dismissSuggestions()
      const token = ++shortLinkToken
      shortLinkResolving.value = true
      shortLinkError.value = ''
      shortLinkCanRetry.value = false

      try {
        const resolved = await services.link.resolveShort(parsed.url)
        if (token !== shortLinkToken) return
        const routeTarget = buildResolvedLinkRoute(resolved)
        if (!routeTarget) {
          shortLinkError.value = '该短链指向暂不支持的 B 站页面'
          shortLinkCanRetry.value = false
          return
        }
        const params = routeTarget.query ? new URLSearchParams(routeTarget.query).toString() : ''
        navigate(params ? `${routeTarget.path}?${params}` : routeTarget.path)
      } catch (error) {
        if (token !== shortLinkToken) return
        const appError = error instanceof AppError ? error : new AppError('UNEXPECTED_ERROR', true)
        if (appError.code === 'INVALID_REQUEST') {
          shortLinkError.value = humanizeAppError(appError, '仅支持解析 B 站官方短链')
          shortLinkCanRetry.value = false
        } else {
          shortLinkError.value = '短链已失效或解析超时'
          shortLinkCanRetry.value = true
        }
      } finally {
        if (token === shortLinkToken) {
          shortLinkResolving.value = false
        }
      }
    },
    submitForm() {
      if (quickJump.value?.isUrl) {
        actions.openQuickJump()
        return Promise.resolve()
      }
      if (liveQuickJump.value?.isUrl) {
        actions.openLiveQuickJump()
        return Promise.resolve()
      }
      if (shortLink.value) {
        return actions.resolveShortLink()
      }
      if (suggestOpen.value && activeSuggestionIndex.value >= 0) {
        const chosen = suggestions.value[activeSuggestionIndex.value]
        if (chosen) return actions.selectKeyword(chosen)
      }
      return runActive(false)
    },
    setActiveTab(tab: SearchTab, options?: { run?: boolean }) {
      if (store.activeTab === tab) return Promise.resolve()
      store.setActiveTab(tab)
      followError.value = ''
      followRequiresLogin.value = false
      if (options?.run === false) return Promise.resolve()
      const keyword = resolveEffectiveKeyword()
      if (!keyword) return Promise.resolve()
      if (tab === 'user') {
        const expectedUserSig = `${keyword}|${store.userOrder}|${store.userType}`
        if (
          store.userSignature !== expectedUserSig
          || store.userKeyword !== keyword
          || store.userStatus === 'idle'
          || store.userStatus === 'error'
        ) {
          return runUsers(false, keyword)
        }
        return Promise.resolve()
      }
      if (tab === 'bangumi' || tab === 'ft') {
        const bucket = store.pgcBuckets[tab]
        if (bucket.keyword !== keyword || bucket.status === 'idle' || bucket.status === 'error') {
          return runPgc(tab, false, keyword)
        }
        return Promise.resolve()
      }
      if (tab === 'live') {
        const bucket = store.liveSearch
        if (bucket.keyword !== keyword || bucket.status === 'idle' || bucket.status === 'error') {
          return runLive(false, keyword)
        }
        return Promise.resolve()
      }
      const expectedSig = `${keyword}|${store.order}|${store.duration}|${store.tid}|${store.pubtimeRange}`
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
    setTid(tid: SearchTid, options?: { run?: boolean }) {
      const normalized = normalizeSearchTid(tid)
      if (store.tid === normalized) return Promise.resolve()
      store.setTid(normalized)
      if (options?.run === false) return Promise.resolve()
      const keyword = resolveEffectiveKeyword()
      if (!keyword) return Promise.resolve()
      return runVideos(false, keyword)
    },
    setPubtimeRange(range: SearchPubtimeRange, options?: { run?: boolean }) {
      const normalized = normalizeSearchPubtimeRange(range)
      if (store.pubtimeRange === normalized) return Promise.resolve()
      store.setPubtimeRange(normalized)
      if (options?.run === false) return Promise.resolve()
      const keyword = resolveEffectiveKeyword()
      if (!keyword) return Promise.resolve()
      return runVideos(false, keyword)
    },
    resetFilters() {
      if (
        store.order === 'totalrank'
        && store.duration === 0
        && store.tid === 0
        && store.pubtimeRange === 'all'
      ) {
        return Promise.resolve()
      }
      store.resetFilters()
      const keyword = resolveEffectiveKeyword()
      if (!keyword) return Promise.resolve()
      return runVideos(false, keyword)
    },
    setUserOrder(order: SearchUserOrder, options?: { run?: boolean }) {
      const normalized = normalizeSearchUserOrder(order)
      if (store.userOrder === normalized) return Promise.resolve()
      store.setUserOrder(normalized)
      if (options?.run === false) return Promise.resolve()
      const keyword = resolveEffectiveKeyword()
      if (!keyword || store.activeTab !== 'user') return Promise.resolve()
      return runUsers(false, keyword)
    },
    setUserType(userType: SearchUserType, options?: { run?: boolean }) {
      const normalized = normalizeSearchUserType(userType)
      if (store.userType === normalized) return Promise.resolve()
      store.setUserType(normalized)
      if (options?.run === false) return Promise.resolve()
      const keyword = resolveEffectiveKeyword()
      if (!keyword || store.activeTab !== 'user') return Promise.resolve()
      return runUsers(false, keyword)
    },
    resetUserFilters(options?: { run?: boolean }) {
      if (store.userOrder === 'default' && store.userType === 0) {
        return Promise.resolve()
      }
      store.resetUserFilters()
      if (options?.run === false) return Promise.resolve()
      const keyword = resolveEffectiveKeyword()
      if (!keyword || store.activeTab !== 'user') return Promise.resolve()
      return runUsers(false, keyword)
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
      if (store.activeTab === 'bangumi') {
        return store.pgcBuckets.bangumi.hasMore ? runPgc('bangumi', true) : Promise.resolve()
      }
      if (store.activeTab === 'ft') {
        return store.pgcBuckets.ft.hasMore ? runPgc('ft', true) : Promise.resolve()
      }
      if (store.activeTab === 'live') {
        return store.liveSearch.hasMore ? runLive(true) : Promise.resolve()
      }
      return store.nextCursor ? runVideos(true) : Promise.resolve()
    },
    openVideo(videoId: string) {
      navigate(`/video/${videoId}`)
    },
    openPgc(seasonId: number) {
      if (!Number.isSafeInteger(seasonId) || seasonId <= 0) return
      const found =
        store.pgcBuckets.bangumi.items.find((item) => item.seasonId === seasonId)
        ?? store.pgcBuckets.ft.items.find((item) => item.seasonId === seasonId)
      const mediaKey = `ss${seasonId}`
      if (found) {
        mediaStore.remember({
          mediaKey,
          title: found.title,
          authorName: found.seasonTypeName || '番剧',
          coverUrl: found.coverId,
        })
      }
      navigate(`/video/${mediaKey}`)
    },
    openLiveRoom(roomId: number) {
      if (!Number.isSafeInteger(roomId) || roomId <= 0) return
      navigate(`/live/${roomId}`)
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

  const vm = computed<SearchPageViewModel>(() => {
    const bangumiBucket = store.pgcBuckets.bangumi
    const ftBucket = store.pgcBuckets.ft
    const liveBucket = store.liveSearch
    const liveItems: SearchLiveCardView[] = liveBucket.items
      .filter((item) => !blocklistStore.isUpBlocked(item.uid) && !blocklistStore.isTextBlocked(item.title))
      .map((item) => ({
        roomId: item.roomId,
        uid: item.uid,
        title: item.title,
        uname: item.uname,
        avatarUrl: item.avatarUrl,
        coverUrl: item.coverUrl,
        onlineLabel: `${formatCount(item.online)}人气`,
        cateName: item.cateName,
        liveStatus: item.liveStatus,
      }))
    return {
      query: query.value,
      quickJump: quickJump.value,
      liveQuickJump: liveQuickJump.value,
      shortLink: shortLink.value,
      shortLinkResolving: shortLinkResolving.value,
      shortLinkError: shortLinkError.value,
      shortLinkCanRetry: shortLinkCanRetry.value,
      activeTab: store.activeTab,
      order: store.order,
      duration: store.duration,
      tid: store.tid,
      pubtimeRange: store.pubtimeRange,
      hasActiveFilters:
        store.order !== 'totalrank'
        || store.duration !== 0
        || store.tid !== 0
        || store.pubtimeRange !== 'all',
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
      bangumiStatus: bangumiBucket.status,
      bangumiItems: bangumiBucket.items.map(mapPgcCard),
      bangumiTotalLabel: bangumiBucket.total ? `${bangumiBucket.total} 部番剧` : '',
      bangumiHasMore: bangumiBucket.hasMore,
      bangumiErrorCode: bangumiBucket.errorCode,
      bangumiCanRetry: bangumiBucket.canRetry,
      ftStatus: ftBucket.status,
      ftItems: ftBucket.items.map(mapPgcCard),
      ftTotalLabel: ftBucket.total ? `${ftBucket.total} 部影视` : '',
      ftHasMore: ftBucket.hasMore,
      ftErrorCode: ftBucket.errorCode,
      ftCanRetry: ftBucket.canRetry,
      liveStatus: liveBucket.status,
      liveItems,
      liveTotalLabel: liveBucket.total ? `${liveBucket.total} 个直播间` : '',
      liveHasMore: liveBucket.hasMore,
      liveErrorCode: liveBucket.errorCode,
      liveCanRetry: liveBucket.canRetry,
      userOrder: store.userOrder,
      userType: store.userType,
      hasActiveUserFilters: store.userOrder !== 'default' || store.userType !== 0,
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
    }
  })

  return { vm, actions }
}

function formatDuration(value: number) {
  const seconds = Math.floor(value / 1_000)
  return `${String(Math.floor(seconds / 60)).padStart(2, '0')}:${String(seconds % 60).padStart(2, '0')}`
}

function formatCount(value: number) {
  if (!Number.isFinite(value) || value < 0) return '0'
  if (value >= 100_000_000) return `${(value / 100_000_000).toFixed(1)}亿`
  if (value >= 10_000) return `${(value / 10_000).toFixed(1)}万`
  return String(Math.floor(value))
}
