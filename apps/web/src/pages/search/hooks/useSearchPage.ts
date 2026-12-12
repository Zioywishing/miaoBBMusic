import { computed, getCurrentInstance, onActivated, onBeforeUnmount, onDeactivated, ref, type ComponentPublicInstance } from 'vue'
import type { NativeServices } from '@/services/NativeServices'
import { useCatalogStore } from '@/stores/catalog'
import { useHistoryStore } from '@/stores/history'
import { AppError } from '@/types/app'
import type { SearchPageViewModel } from '@/pages/search/types'

const SUGGEST_DEBOUNCE_MS = 200

export function useSearchPage(services: NativeServices, navigate: (path: string) => void) {
  const store = useCatalogStore()
  const historyStore = useHistoryStore()
  const query = ref(store.keyword)
  const suggestions = ref<string[]>([])
  const suggestOpen = ref(false)
  const activeSuggestionIndex = ref(-1)

  let observer: IntersectionObserver | null = null
  let visibilityCheck = 0
  let suggestTimer = 0
  let suggestToken = 0
  let suggestDismissed = false
  let trigger: Element | null = null
  let active = true

  function clearSuggestTimer() {
    window.clearTimeout(suggestTimer)
    suggestTimer = 0
  }

  function disconnect() {
    observer?.disconnect()
    observer = null
    window.clearTimeout(visibilityCheck)
    clearSuggestTimer()
  }

  function dismissSuggestions() {
    suggestDismissed = true
    suggestToken += 1
    clearSuggestTimer()
    suggestOpen.value = false
    activeSuggestionIndex.value = -1
  }

  async function run(append: boolean) {
    if (store.status === 'loading') return
    const keyword = query.value.trim()
    if (!keyword) return
    if (!append) {
      dismissSuggestions()
      historyStore.addSearchHistory(keyword)
      void services.searchMeta.addHistory(keyword)
        .then((items) => { historyStore.setSearchHistory(items) })
        .catch(() => undefined)
    }
    store.begin(keyword, append)
    try {
      const result = await services.catalog.search({ keyword, cursor: append ? store.nextCursor : '' })
      store.complete(result.videos, result.nextCursor, result.total, append)
    } catch (error) {
      const appError = error instanceof AppError ? error : new AppError('UNEXPECTED_ERROR', false)
      store.fail(appError.code, appError.canRetry)
    }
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
    async loadMeta() {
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
      return run(false)
    },
    submitForm() {
      if (suggestOpen.value && activeSuggestionIndex.value >= 0) {
        const chosen = suggestions.value[activeSuggestionIndex.value]
        if (chosen) return actions.selectKeyword(chosen)
      }
      return run(false)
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
    search: () => run(false),
    loadMore: () => store.nextCursor ? run(true) : Promise.resolve(),
    openVideo(videoId: string) {
      navigate(`/video/${videoId}`)
    },
    retry: () => run(false),
    setLoadMoreTrigger(element: Element | ComponentPublicInstance | null) {
      observer?.disconnect()
      observer = null
      window.clearTimeout(visibilityCheck)
      trigger = element instanceof Element ? element : null
      if (!trigger || !active || typeof IntersectionObserver === 'undefined') return
      observer = new IntersectionObserver((entries) => {
        if (active && entries.some((entry) => entry.isIntersecting) && store.nextCursor && store.status === 'ready') {
          void run(true)
        }
      }, { rootMargin: '360px 0px' })
      observer.observe(trigger)
      visibilityCheck = window.setTimeout(() => {
        const bounds = trigger?.getBoundingClientRect()
        if (active && bounds && bounds.top <= window.innerHeight + 360 && bounds.bottom >= -360 && store.nextCursor && store.status === 'ready') {
          void run(true)
        }
      })
    },
  }

  if (getCurrentInstance()) {
    onActivated(() => { active = true; actions.setLoadMoreTrigger(trigger) })
    onDeactivated(() => { active = false; disconnect(); dismissSuggestions() })
    onBeforeUnmount(disconnect)
  }

  const vm = computed<SearchPageViewModel>(() => ({
    query: query.value,
    status: store.status,
    videos: store.videos.map((video) => ({
      videoId: video.videoId,
      title: video.title,
      authorName: video.authorName,
      authorId: video.authorId ?? undefined,
      coverUrl: video.coverId,
      durationLabel: formatDuration(video.durationMs),
      playCountLabel: video.plays >= 10_000 ? `${(video.plays / 10_000).toFixed(1)}万` : String(video.plays),
      danmakuLabel: typeof video.danmakuCount === 'number' && video.danmakuCount > 0
        ? (video.danmakuCount >= 10_000 ? `${(video.danmakuCount / 10_000).toFixed(1)}万` : String(video.danmakuCount))
        : undefined,
      rcmdReason: video.rcmdReason ?? undefined,
      tone: video.tone,
    })),
    totalLabel: store.total ? `${store.total} 个结果` : '',
    hasMore: Boolean(store.nextCursor),
    errorCode: store.errorCode,
    canRetry: store.canRetry,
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
