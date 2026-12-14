import { computed, getCurrentInstance, onBeforeUnmount, reactive, ref } from 'vue'
import type {
  ActiveDynamicDrawer,
  MessageRowView,
  MessagesPageViewModel,
  MessagesTabStatus,
} from '@/pages/messages/types'
import type { NativeServices } from '@/services/NativeServices'
import { useAuthStore } from '@/stores/auth'
import { useMediaStore } from '@/stores/media'
import { useMessagesStore } from '@/stores/messages'
import { AppError } from '@/types/app'
import type { CommentTargetInput } from '@/types/comments'
import type { MessageItem, MessageKind, MessagesPage, MessageTarget } from '@/types/messages'
import { humanizeAppError } from '@/utils/errorMessage'

export type {
  ActiveDynamicDrawer,
  MessageRowView,
  MessagesPageViewModel,
  MessagesTabStatus,
} from '@/pages/messages/types'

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

export function isDynamicDrawerTarget(
  target: MessageTarget | null | undefined,
): target is MessageTarget & { oidStr: string; replyType: 11 | 17 } {
  if (!target || target.kind !== 'dynamic') return false
  const oidStr = target.oidStr?.trim() ?? ''
  if (!/^\d+$/.test(oidStr) || oidStr === '0') return false
  return target.replyType === 11 || target.replyType === 17
}

function isValidOidStr(value: string | null | undefined): value is string {
  const trimmed = value?.trim() ?? ''
  return /^\d+$/.test(trimmed) && trimmed !== '0'
}

export function canQuickAction(item: MessageItem): boolean {
  if (item.kind !== 'reply' && item.kind !== 'at') return false
  const target = item.target
  if (!target || target.kind === 'other') return false
  if (typeof target.rpid !== 'number' || !Number.isFinite(target.rpid) || target.rpid <= 0) {
    return false
  }
  const replyType = target.replyType
  if (replyType !== 1 && replyType !== 11 && replyType !== 17) return false
  const hasOid = isValidOidStr(target.oidStr)
  const hasAid = typeof target.aid === 'number' && Number.isFinite(target.aid) && target.aid > 0
  const hasVideoId = target.kind === 'video' && Boolean(target.bvid?.trim())
  return hasOid || hasAid || hasVideoId
}

export function buildCommentTargetInput(target: MessageTarget): CommentTargetInput {
  const input: CommentTargetInput = {}
  const bvid = target.bvid?.trim() ?? ''
  if (bvid && target.kind === 'video') {
    input.videoId = bvid
  }
  if (isValidOidStr(target.oidStr)) {
    input.oidStr = target.oidStr.trim()
  } else if (typeof target.aid === 'number' && Number.isFinite(target.aid) && target.aid > 0) {
    const aid = Math.floor(target.aid)
    input.aid = aid
    input.oidStr = String(aid)
  }
  if (target.replyType === 1 || target.replyType === 11 || target.replyType === 17) {
    input.replyType = target.replyType
  }
  return input
}

export function formatQuickReplyMessage(
  rawDraft: string,
  actorName: string,
  root: number,
  parent: number,
): string {
  const trimmed = rawDraft.trim()
  if (!trimmed) return ''
  const name = actorName.trim()
  if (!name || root === parent) return trimmed
  if (/^回复\s*@/.test(trimmed)) return trimmed
  return `回复 @${name} :${trimmed}`
}

function buildDynamicDrawerTitle(item: MessageItem): string {
  const raw = (item.target?.title?.trim() || item.sourceExcerpt?.trim() || '').replace(/\s+/g, ' ')
  if (!raw) return '动态评论'
  const chars = Array.from(raw)
  const short = chars.length > 18 ? `${chars.slice(0, 18).join('')}…` : raw
  return `评论 · ${short}`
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
  const activeDynamicDrawer = ref<ActiveDynamicDrawer | null>(null)
  const feedbackNotice = ref('')
  let feedbackTimer: ReturnType<typeof setTimeout> | null = null

  // Pillar 2: In-place quick like & single-row accordion quick reply state
  const likingIds = ref<Record<number, boolean>>({})
  const repliedIds = ref<Record<number, boolean>>({})
  const activeReplyId = ref<number | null>(null)
  const replyDraft = ref('')
  const replySubmitting = ref(false)
  const replyError = ref<string | null>(null)
  let replySubmitToken = 0

  function clearFeedbackNotice() {
    feedbackNotice.value = ''
    if (feedbackTimer !== null) {
      clearTimeout(feedbackTimer)
      feedbackTimer = null
    }
  }

  function showFeedbackNotice(text: string, durationMs = 4_000) {
    feedbackNotice.value = text
    if (feedbackTimer !== null) clearTimeout(feedbackTimer)
    feedbackTimer = setTimeout(() => {
      feedbackNotice.value = ''
      feedbackTimer = null
    }, durationMs)
  }

  function closeQuickReply(force = false) {
    if (replySubmitting.value && !force) return
    if (force) {
      replySubmitToken += 1
      replySubmitting.value = false
    }
    activeReplyId.value = null
    replyDraft.value = ''
    replyError.value = null
  }

  if (getCurrentInstance()) {
    onBeforeUnmount(() => {
      clearFeedbackNotice()
      activeDynamicDrawer.value = null
      closeQuickReply(true)
    })
  }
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

  function setItemLikedState(kind: MessageKind, messageId: number, liked: boolean) {
    const bucket = buckets[kind]
    const idx = bucket.items.findIndex((entry) => entry.id === messageId)
    if (idx < 0) return
    const current = bucket.items[idx]!
    if (!current.target) return
    const next = [...bucket.items]
    next[idx] = {
      ...current,
      target: {
        ...current.target,
        liked,
      },
    }
    bucket.items = next
  }

  function resetAll() {
    authRequired.value = false
    activeDynamicDrawer.value = null
    clearFeedbackNotice()
    closeQuickReply(true)
    likingIds.value = {}
    repliedIds.value = {}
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
      const message = humanizeAppError(error, '消息加载失败，请重试')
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

  async function toggleQuickLike(item: MessageItem) {
    if (!canQuickAction(item)) return
    if (authStore.status !== 'authenticated') {
      authRequired.value = true
      return
    }
    if (likingIds.value[item.id]) return
    const target = item.target
    if (!target || !target.rpid) return

    const prevLiked = Boolean(target.liked)
    const nextLiked = !prevLiked
    const kind = item.kind

    likingIds.value = { ...likingIds.value, [item.id]: true }
    setItemLikedState(kind, item.id, nextLiked)

    try {
      const result = await services.comments.like({
        ...buildCommentTargetInput(target),
        rpid: target.rpid,
        liked: nextLiked,
      })
      setItemLikedState(kind, item.id, Boolean(result.liked))
    } catch (error) {
      setItemLikedState(kind, item.id, prevLiked)
      if (error instanceof AppError && error.code === 'AUTH_REQUIRED') {
        authRequired.value = true
        closeQuickReply(true)
        return
      }
      showFeedbackNotice(
        humanizeAppError(error, nextLiked ? '点赞失败，请重试。' : '取消点赞失败，请重试。'),
      )
    } finally {
      const next = { ...likingIds.value }
      delete next[item.id]
      likingIds.value = next
    }
  }

  function toggleQuickReply(item: MessageItem) {
    if (!canQuickAction(item)) return
    if (replySubmitting.value) return
    if (activeReplyId.value === item.id) {
      closeQuickReply()
      return
    }
    activeReplyId.value = item.id
    replyDraft.value = ''
    replyError.value = null
  }

  function updateReplyDraft(value: string) {
    replyDraft.value = value
    if (replyError.value) {
      replyError.value = null
    }
  }

  function cancelQuickReply() {
    closeQuickReply()
  }

  async function submitQuickReply(item: MessageItem) {
    if (!canQuickAction(item)) return
    if (replySubmitting.value) return
    if (authStore.status !== 'authenticated') {
      authRequired.value = true
      closeQuickReply(true)
      return
    }
    const target = item.target
    if (!target || !target.rpid) return
    const trimmed = replyDraft.value.trim()
    if (!trimmed) return
    if (trimmed.length > 1000) {
      replyError.value = '回复内容不能超过 1000 字'
      return
    }

    const rpid = target.rpid
    const root = target.rootRpid && target.rootRpid > 0 ? target.rootRpid : rpid
    const parent = rpid
    const message = formatQuickReplyMessage(trimmed, item.actorName, root, parent)
    if (!message) return

    replySubmitting.value = true
    replyError.value = null
    const token = ++replySubmitToken

    try {
      await services.comments.post({
        ...buildCommentTargetInput(target),
        message,
        root,
        parent,
      })
      if (token !== replySubmitToken) return
      repliedIds.value = { ...repliedIds.value, [item.id]: true }
      activeReplyId.value = null
      replyDraft.value = ''
      replyError.value = null
      showFeedbackNotice('已回复', 3_000)
    } catch (error) {
      if (token !== replySubmitToken) return
      if (error instanceof AppError && error.code === 'AUTH_REQUIRED') {
        authRequired.value = true
        closeQuickReply(true)
        return
      }
      // Keep replyDraft intact on failure so the user never loses what they typed!
      replyError.value = humanizeAppError(error, '回复发送失败，请重试。')
    } finally {
      if (token === replySubmitToken) {
        replySubmitting.value = false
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
      clearFeedbackNotice()
      closeQuickReply(true)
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
    toggleQuickLike,
    toggleQuickReply,
    updateReplyDraft,
    cancelQuickReply,
    submitQuickReply,
    openMessage(item: MessageItem) {
      const target = item.target
      // Branch 1: Video / PGC notification -> /video/:id?tab=comments&rpid=...(&root=...)
      if (target?.bvid && target.kind !== 'other') {
        closeQuickReply(true)
        activeDynamicDrawer.value = null
        clearFeedbackNotice()
        if (target.coverUrl || target.title) {
          mediaStore.remember({
            mediaKey: target.bvid,
            title: target.title,
            authorName: item.actorName,
            coverUrl: target.coverUrl ?? '',
          })
        }
        const query: Record<string, string> = { tab: 'comments' }
        if (target.rpid && target.rpid > 0) {
          query.rpid = String(target.rpid)
        }
        if (target.rootRpid && target.rootRpid > 0 && target.rootRpid !== target.rpid) {
          query.root = String(target.rootRpid)
        }
        navigate({
          path: `/video/${encodeURIComponent(target.bvid)}`,
          query,
        })
        return
      }

      // Branch 2: Dynamic comment notification -> in-place UiDrawer + CommentSection
      if (isDynamicDrawerTarget(target)) {
        closeQuickReply(true)
        clearFeedbackNotice()
        activeDynamicDrawer.value = {
          oidStr: target.oidStr.trim(),
          replyType: target.replyType,
          rpid: target.rpid && target.rpid > 0 ? target.rpid : null,
          rootRpid: target.rootRpid && target.rootRpid > 0 ? target.rootRpid : null,
          title: buildDynamicDrawerTitle(item),
        }
        return
      }

      // Branch 3: Non-commentable content (article/other or dynamic without valid oid/type) -> honest feedback, never hijack to stranger's space
      if (target) {
        showFeedbackNotice('暂不支持站内查看该类型内容的原评论，可点击头像查看对方空间')
        return
      }

      if (item.actorMid) {
        closeQuickReply(true)
        activeDynamicDrawer.value = null
        navigate(`/space/${encodeURIComponent(item.actorMid)}`)
      }
    },
    closeDynamicDrawer() {
      activeDynamicDrawer.value = null
    },
    dismissFeedbackNotice() {
      clearFeedbackNotice()
    },
    openActor(mid: string) {
      const trimmed = mid.trim()
      if (!trimmed) return
      closeQuickReply(true)
      activeDynamicDrawer.value = null
      navigate(`/space/${encodeURIComponent(trimmed)}`)
    },
    goLogin() {
      closeQuickReply(true)
      activeDynamicDrawer.value = null
      navigate('/login')
    },
    deactivate() {
      activeDynamicDrawer.value = null
      closeQuickReply(true)
      clearFeedbackNotice()
    },
  }

  const vm = computed<MessagesPageViewModel>(() => {
    const tab = activeTab.value
    const bucket = buckets[tab]
    const tabAllowsInline = tab === 'reply' || tab === 'at'
    const items: MessageRowView[] = bucket.items.map((item) => {
      const inlineAllowed = tabAllowsInline && canQuickAction(item)
      return {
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
        clickable: Boolean(
          (item.target?.bvid && item.target.kind !== 'other')
          || isDynamicDrawerTarget(item.target)
          || item.target?.kind === 'other'
          || (!item.target && item.actorMid),
        ),
        canInlineInteract: inlineAllowed,
        liked: inlineAllowed && Boolean(item.target?.liked),
        likePending: Boolean(likingIds.value[item.id]),
        replied: Boolean(repliedIds.value[item.id]),
        raw: item,
      }
    })

    return {
      loggedIn: isAuthenticated(),
      activeTab: tab,
      tabUnread: { ...tabUnread },
      status: bucket.status,
      items,
      hasMore: bucket.hasMore,
      refreshing: bucket.refreshing,
      loadingMore: bucket.loadingMore,
      errorMessage: bucket.error,
      loadMoreError: bucket.loadMoreError,
      activeDynamicDrawer: activeDynamicDrawer.value,
      feedbackNotice: feedbackNotice.value,
      activeReplyId: tabAllowsInline ? activeReplyId.value : null,
      replyDraft: replyDraft.value,
      replySubmitting: replySubmitting.value,
      replyError: replyError.value,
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
