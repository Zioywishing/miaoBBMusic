import { computed, reactive, ref } from 'vue'
import type { NativeServices } from '@/services/NativeServices'
import { useAuthStore } from '@/stores/auth'
import { useBlocklistStore } from '@/stores/blocklist'
import { AppError } from '@/types/app'
import type { LiveRoomSummary } from '@/types/live'

export type LiveHubTab = 'followed' | 'popular'
export type LiveHubStatus = 'idle' | 'loading' | 'ready' | 'empty' | 'error'

interface LiveBucket {
  status: LiveHubStatus
  items: LiveRoomSummary[]
  page: number
  hasMore: boolean
  loadingMore: boolean
  refreshing: boolean
  error: string | null
  loadMoreError: string | null
  loaded: boolean
  token: number
}

function createBucket(): LiveBucket {
  return {
    status: 'idle',
    items: [],
    page: 0,
    hasMore: false,
    loadingMore: false,
    refreshing: false,
    error: null,
    loadMoreError: null,
    loaded: false,
    token: 0,
  }
}

export interface LiveRoomCardView {
  roomId: number
  uid: string
  title: string
  uname: string
  coverUrl: string
  onlineLabel: string
  areaName: string
}

export interface LivePageViewModel {
  loggedIn: boolean
  activeTab: LiveHubTab
  requiresLogin: boolean
  status: LiveHubStatus
  rooms: LiveRoomCardView[]
  hasMore: boolean
  loadingMore: boolean
  refreshing: boolean
  errorMessage: string | null
  loadMoreError: string | null
}

export function useLivePage(
  services: NativeServices,
  navigate: (to: string) => void,
) {
  const authStore = useAuthStore()
  const blocklistStore = useBlocklistStore()

  const activeTab = ref<LiveHubTab>(authStore.status === 'authenticated' ? 'followed' : 'popular')
  const followedAuthRequired = ref(false)
  const buckets = reactive<Record<LiveHubTab, LiveBucket>>({
    followed: createBucket(),
    popular: createBucket(),
  })

  async function requestTab(tab: LiveHubTab, options: { append?: boolean; refresh?: boolean } = {}) {
    const bucket = buckets[tab]
    if (tab === 'followed' && authStore.status !== 'authenticated') {
      followedAuthRequired.value = true
      bucket.status = 'idle'
      bucket.items = []
      bucket.loaded = false
      return
    }

    const append = Boolean(options.append)
    const refresh = Boolean(options.refresh)
    if (append && (bucket.loadingMore || !bucket.hasMore || bucket.status === 'loading')) return

    const token = ++bucket.token
    const nextPage = append ? Math.max(1, bucket.page) + 1 : 1
    bucket.error = null
    bucket.loadMoreError = null

    if (append) {
      bucket.loadingMore = true
    } else if (refresh && bucket.items.length > 0) {
      bucket.refreshing = true
    } else {
      bucket.status = 'loading'
      bucket.items = []
      bucket.page = 0
      bucket.hasMore = false
    }

    try {
      const result = tab === 'followed'
        ? await services.live.followed(nextPage)
        : await services.live.popular(nextPage)
      if (token !== bucket.token) return
      if (tab === 'followed') followedAuthRequired.value = false
      bucket.loaded = true
      if (append) {
        const seen = new Set(bucket.items.map((item) => item.roomId))
        bucket.items = [...bucket.items, ...result.items.filter((item) => !seen.has(item.roomId))]
      } else {
        bucket.items = [...result.items]
      }
      bucket.page = result.page
      bucket.hasMore = result.hasMore
      bucket.status = bucket.items.length > 0 ? 'ready' : 'empty'
    } catch (error) {
      if (token !== bucket.token) return
      const appError = error instanceof AppError ? error : new AppError('UNEXPECTED_ERROR', true)
      if (tab === 'followed' && appError.code === 'AUTH_REQUIRED') {
        followedAuthRequired.value = true
        bucket.status = 'idle'
        return
      }
      const message = '直播列表加载失败，请重试'
      if (append && bucket.items.length > 0) {
        bucket.loadMoreError = message
      } else {
        bucket.error = message
        if (bucket.items.length === 0) bucket.status = 'error'
      }
    } finally {
      if (token === bucket.token) {
        bucket.loadingMore = false
        bucket.refreshing = false
      }
    }
  }

  const actions = {
    async ensureLoaded() {
      const tab = activeTab.value
      if (tab === 'followed' && authStore.status !== 'authenticated') {
        followedAuthRequired.value = true
        return
      }
      const bucket = buckets[tab]
      if (bucket.loaded && bucket.items.length > 0) return
      if (bucket.status === 'loading') return
      await requestTab(tab)
    },
    async selectTab(tab: LiveHubTab) {
      if (activeTab.value === tab) return
      activeTab.value = tab
      const bucket = buckets[tab]
      if (!bucket.loaded && bucket.status !== 'loading') {
        await requestTab(tab)
      }
    },
    async refresh() {
      await requestTab(activeTab.value, { refresh: true })
    },
    async loadMore() {
      await requestTab(activeTab.value, { append: true })
    },
    async retry() {
      const bucket = buckets[activeTab.value]
      await requestTab(activeTab.value, { refresh: bucket.items.length > 0 })
    },
    openRoom(roomId: number) {
      navigate(`/live/${roomId}`)
    },
    openAnchor(uid: string) {
      const trimmed = uid.trim()
      if (!trimmed) return
      navigate(`/space/${encodeURIComponent(trimmed)}`)
    },
    goLogin() {
      navigate('/login')
    },
  }

  const vm = computed<LivePageViewModel>(() => {
    const tab = activeTab.value
    const bucket = buckets[tab]
    const requiresLogin = tab === 'followed' && (authStore.status !== 'authenticated' || followedAuthRequired.value)
    const rooms: LiveRoomCardView[] = bucket.items
      .filter((item) => !blocklistStore.isUpBlocked(item.uid) && !blocklistStore.isTextBlocked(item.title))
      .map((item) => ({
        roomId: item.roomId,
        uid: item.uid,
        title: item.title,
        uname: item.uname,
        coverUrl: item.coverUrl,
        onlineLabel: `${formatOnline(item.online)}人气`,
        areaName: item.areaName,
      }))

    return {
      loggedIn: authStore.status === 'authenticated',
      activeTab: tab,
      requiresLogin,
      status: bucket.status,
      rooms,
      hasMore: bucket.hasMore,
      loadingMore: bucket.loadingMore,
      refreshing: bucket.refreshing,
      errorMessage: bucket.error,
      loadMoreError: bucket.loadMoreError,
    }
  })

  return { vm, actions }
}

function formatOnline(value: number): string {
  if (!Number.isFinite(value) || value < 0) return '0'
  if (value >= 100_000_000) return `${(value / 100_000_000).toFixed(1)}亿`
  if (value >= 10_000) return `${(value / 10_000).toFixed(1)}万`
  return String(Math.floor(value))
}
