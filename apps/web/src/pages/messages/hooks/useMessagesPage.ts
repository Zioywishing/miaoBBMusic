import { computed, reactive, ref } from 'vue'
import type { NativeServices } from '@/services/NativeServices'
import { useAuthStore } from '@/stores/auth'
import { useMediaStore } from '@/stores/media'
import { useMessagesStore } from '@/stores/messages'
import { AppError } from '@/types/app'
import type { MessageItem, MessageKind, MessagesPage } from '@/types/messages'

export type MessagesTabStatus = 'idle' | 'loading' | 'ready' | 'empty' | 'error'

interface TabBucket {
  status: MessagesTabStatus
  items: MessageItem[]
  cursorId: number | null
  cursorTime: number | null
  hasMore: boolean
  loadingMore: boolean
  refreshing: boolean
  error: string | null
  loadMoreError: string | null
  loaded: boolean
  token: number
}

function createBucket(): TabBucket {
  return {
    status: 'idle',
    items: [],
    cursorId: null,
    cursorTime: null,
    hasMore: false,
    loadingMore: false,
    refreshing: false,
    error: null,
    loadMoreError: null,
    loaded: false,
    token: 0,
  }
}

export interface MessageRowView {
  id: number
  kind: MessageKind
  actorMid: string | null
  actorName: string
  actorInitial: string
  actorAvatarUrl: string | null
  actionSummary: string
  title: string | null
  content: string
  sourceExcerpt: string | null
  timeLabel: string
  targetCoverUrl: string | null
  targetTitle: string
  clickable: boolean
  raw: MessageItem
}

export interface MessagesPageViewModel {
  loggedIn: boolean
  activeTab: MessageKind
  tabUnread: Record<MessageKind, boolean>
  status: MessagesTabStatus
  items: MessageRowView[]
  hasMore: boolean
  refreshing: boolean
  loadingMore: boolean
  errorMessage: string | null
  loadMoreError: string | null
}

const KINDS: readonly MessageKind[] = ['reply', 'at', 'like', 'system']

export function useMessagesPage(
  services: NativeServices,
  navigate: (to: string | { path: string; query?: Record<string, string> }) => void,
) {
  const authStore = useAuthStore()
  const mediaStore = useMediaStore()
  const messagesStore = useMessagesStore()

  const activeTab = ref<MessageKind>('reply')
  const authRequired = ref(false)
  const tabUnread = reactive<Record<MessageKind, boolean>>({
    reply: false,
    at: false,
    like: false,
    system: false,
  })
  const buckets = reactive<Record<MessageKind, TabBucket>>({
    reply: createBucket(),
    at: createBucket(),
    like: createBucket(),
    system: createBucket(),
  })

  function isAuthenticated(): boolean {
    return authStore.status === 'authenticated' && !authRequired.value
  }

  function resetAll() {
    authRequired.value = false
    for (const kind of KINDS) {
      tabUnread[kind] = false
      const b = buckets[kind]
      b.token++
      b.status = 'idle'
      b.items = []
      b.cursorId = null
      b.cursorTime = null
      b.hasMore = false
      b.loadingMore = false
      b.refreshing = false
      b.error = null
      b.loadMoreError = null
      b.loaded = false
    }
  }

  async function requestTab(kind: MessageKind, options: { append?: boolean; refresh?: boolean } = {}) {
    if (authStore.status !== 'authenticated') {
      resetAll()
      return
    }
    const bucket = buckets[kind]
    const append = Boolean(options.append)
    const refresh = Boolean(options.refresh)
    if (append && (bucket.loadingMore || !bucket.hasMore || bucket.status === 'loading')) return

    const token = ++bucket.token
    bucket.error = null
    bucket.loadMoreError = null

    if (append) {
      bucket.loadingMore = true
    } else if (refresh && bucket.items.length > 0) {
      bucket.refreshing = true
    } else {
      bucket.status = 'loading'
      bucket.items = []
      bucket.cursorId = null
      bucket.cursorTime = null
      bucket.hasMore = false
    }

    try {
      let page: MessagesPage
      if (kind === 'reply') {
        page = await services.messages.reply(
          append
            ? {
                ...(bucket.cursorId !== null ? { cursorId: bucket.cursorId } : {}),
                ...(bucket.cursorTime !== null ? { cursorTime: bucket.cursorTime } : {}),
              }
            : {},
        )
      } else if (kind === 'at') {
        page = await services.messages.at(
          append
            ? {
                ...(bucket.cursorId !== null ? { cursorId: bucket.cursorId } : {}),
                ...(bucket.cursorTime !== null ? { cursorTime: bucket.cursorTime } : {}),
              }
            : {},
        )
      } else if (kind === 'like') {
        page = await services.messages.like(
          append
            ? {
                ...(bucket.cursorId !== null ? { cursorId: bucket.cursorId } : {}),
                ...(bucket.cursorTime !== null ? { cursorTime: bucket.cursorTime } : {}),
              }
            : {},
        )
      } else {
        page = await services.messages.system(
          append && bucket.cursorId !== null ? { cursor: bucket.cursorId } : {},
        )
      }

      if (token !== bucket.token) return
      authRequired.value = false
      bucket.loaded = true
      if (append) {
        const seen = new Set(bucket.items.map((item) => item.id))
        bucket.items = [...bucket.items, ...page.items.filter((item) => !seen.has(item.id))]
      } else {
        bucket.items = [...page.items]
      }
      bucket.cursorId = page.cursorId
      bucket.cursorTime = page.cursorTime
      bucket.hasMore = page.hasMore
      bucket.status = bucket.items.length > 0 ? 'ready' : 'empty'
      tabUnread[kind] = false
    } catch (error) {
      if (token !== bucket.token) return
      const appError = error instanceof AppError ? error : new AppError('UNEXPECTED_ERROR', true)
      if (appError.code === 'AUTH_REQUIRED') {
        authRequired.value = true
        bucket.status = 'idle'
        return
      }
      const message = '消息加载失败，请重试'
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
    async onEnter() {
      if (authStore.status !== 'authenticated') {
        resetAll()
        return
      }
      // Snapshot per-tab unread markers before optimistically clearing global bell dot
      const snapshot = messagesStore.unread
      if (snapshot.total > 0) {
        tabUnread.reply = tabUnread.reply || snapshot.reply > 0
        tabUnread.at = tabUnread.at || snapshot.at > 0
        tabUnread.like = tabUnread.like || snapshot.like > 0
        tabUnread.system = tabUnread.system || snapshot.system > 0
        messagesStore.clearUnread()
      }
      const current = buckets[activeTab.value]
      if (!current.loaded && current.status !== 'loading') {
        await requestTab(activeTab.value)
      } else {
        tabUnread[activeTab.value] = false
      }
    },
    async selectTab(kind: MessageKind) {
      if (activeTab.value === kind) return
      activeTab.value = kind
      tabUnread[kind] = false
      if (authStore.status !== 'authenticated') return
      const bucket = buckets[kind]
      if (!bucket.loaded && bucket.status !== 'loading') {
        await requestTab(kind)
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
    openMessage(item: MessageItem) {
      if (item.target?.bvid) {
        if (item.target.coverUrl || item.target.title) {
          mediaStore.remember({
            mediaKey: item.target.bvid,
            title: item.target.title,
            authorName: item.actorName,
            coverUrl: item.target.coverUrl ?? '',
          })
        }
        const query: Record<string, string> = { tab: 'comments' }
        if (item.target.rpid) {
          query.rpid = String(item.target.rpid)
        }
        navigate({
          path: `/video/${encodeURIComponent(item.target.bvid)}`,
          query,
        })
        return
      }
      if (item.actorMid) {
        navigate(`/space/${encodeURIComponent(item.actorMid)}`)
      }
    },
    openActor(mid: string) {
      const trimmed = mid.trim()
      if (!trimmed) return
      navigate(`/space/${encodeURIComponent(trimmed)}`)
    },
    goLogin() {
      navigate('/login')
    },
  }

  const vm = computed<MessagesPageViewModel>(() => {
    const bucket = buckets[activeTab.value]
    const items: MessageRowView[] = bucket.items.map((item) => ({
      id: item.id,
      kind: item.kind,
      actorMid: item.actorMid,
      actorName: item.actorName,
      actorInitial: (item.actorName.trim()[0] ?? 'B').toUpperCase(),
      actorAvatarUrl: item.actorAvatarUrl,
      actionSummary: formatActionSummary(item),
      title: item.title,
      content: item.content,
      sourceExcerpt: item.sourceExcerpt,
      timeLabel: formatRelativeTime(item.time),
      targetCoverUrl: item.target?.coverUrl ?? null,
      targetTitle: item.target?.title ?? '',
      clickable: Boolean(item.target?.bvid || item.actorMid),
      raw: item,
    }))

    return {
      loggedIn: isAuthenticated(),
      activeTab: activeTab.value,
      tabUnread: { ...tabUnread },
      status: bucket.status,
      items,
      hasMore: bucket.hasMore,
      refreshing: bucket.refreshing,
      loadingMore: bucket.loadingMore,
      errorMessage: bucket.error,
      loadMoreError: bucket.loadMoreError,
    }
  })

  return { vm, actions }
}

function formatActionSummary(item: MessageItem): string {
  const extra = item.extraActorsCount > 0 ? ` 等 ${item.extraActorsCount + 1} 人` : ''
  if (item.kind === 'reply') return `${extra}回复了你的评论`
  if (item.kind === 'at') return `${extra}@了你`
  if (item.kind === 'like') return `${extra}赞了你的内容`
  return ''
}

function formatRelativeTime(tsSec: number): string {
  if (!Number.isFinite(tsSec) || tsSec <= 0) return ''
  const ms = tsSec > 1_000_000_000_000 ? tsSec : tsSec * 1_000
  const diffSec = Math.max(0, Math.floor((Date.now() - ms) / 1_000))
  if (diffSec < 60) return '刚刚'
  if (diffSec < 3_600) return `${Math.floor(diffSec / 60)}分钟前`
  if (diffSec < 86_400) return `${Math.floor(diffSec / 3_600)}小时前`
  if (diffSec < 86_400 * 7) return `${Math.floor(diffSec / 86_400)}天前`
  const date = new Date(ms)
  if (Number.isNaN(date.getTime())) return ''
  const y = date.getFullYear()
  const m = String(date.getMonth() + 1).padStart(2, '0')
  const d = String(date.getDate()).padStart(2, '0')
  return `${y}-${m}-${d}`
}
