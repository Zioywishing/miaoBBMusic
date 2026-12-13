<script lang="ts">
import type { CommentReplyRequest } from '@/components/comments/CommentItem.vue'

export function formatSubReplyMessage(raw: string, target: CommentReplyRequest): string {
  const trimmed = raw.trim()
  if (!trimmed) return ''
  const name = target.memberName.trim()
  if (!name || target.parent === target.root) return trimmed
  const escaped = name.replace(/[.*+?^${}()|[\]\\]/g, '\\$&')
  const alreadyPrefixed = new RegExp(`^回复\\s*@${escaped}\\s*[:：]`).test(trimmed)
  if (alreadyPrefixed) return trimmed
  return `回复 @${name} :${trimmed}`
}
</script>

<script setup lang="ts">
import { computed, inject, nextTick, onActivated, onBeforeUnmount, onDeactivated, ref, watch } from 'vue'
import { routerKey } from 'vue-router'
import { ChevronLeft, ChevronRight, RotateCcw, Search, Smile, X, ZoomIn, ZoomOut } from '@lucide/vue'
import { registerBackHandler } from '@/app/navigation/back'
import CommentItem, {
  type CommentImagePreviewRequest,
} from '@/components/comments/CommentItem.vue'
import {
  UiButton,
  UiEmptyState,
  UiInlineMessage,
  UiPopover,
  UiSkeleton,
} from '@/components/ui'
import { useServices } from '@/services/context'
import { useAuthStore } from '@/stores/auth'
import { useCommentsStore } from '@/stores/comments'
import { useSettingsStore } from '@/stores/settings'
import { AppError } from '@/types/app'
import type { CommentModel, CommentSort } from '@/types/comments'

const QUICK_EMOJIS = [
  '[doge]',
  '[妙啊]',
  '[支持]',
  '[打call]',
  '[喜欢]',
  '[星星眼]',
  '[笑哭]',
  '[捂脸]',
  '[赞]',
  '[嗑瓜子]',
  '♪',
  '(ง •̀_•́)ง',
] as const

const SORT_OPTIONS: ReadonlyArray<{ value: CommentSort; label: string }> = [
  { value: 'hot', label: '按热度' },
  { value: 'time', label: '按时间' },
]

const props = defineProps<{
  videoId: string
  aid?: number | null
  authorMid?: string | null
}>()

const emit = defineEmits<{
  seek: [ms: number]
  openVideo: [videoId: string]
}>()

const services = useServices()
const commentsStore = useCommentsStore()
const authStore = useAuthStore()
const settingsStore = useSettingsStore()
const router = inject(routerKey, undefined)

const composerFormRef = ref<HTMLFormElement | null>(null)
const composerRef = ref<HTMLTextAreaElement | null>(null)
const loadMoreSentinel = ref<HTMLElement | null>(null)
const draft = ref('')
const composerFocused = ref(false)
const posting = ref(false)
const postError = ref('')
const loadingMore = ref(false)
const loadMoreError = ref('')
const actionNotice = ref('')
const actionNoticeNeedsLogin = ref(false)
const replyTarget = ref<CommentReplyRequest | null>(null)
const replyDraft = ref('')
const replyPosting = ref(false)
const replyError = ref('')
const expandedRoots = ref<Record<number, boolean>>({})
const likingRpids = ref<Set<number>>(new Set())
const deletingRpids = ref<Set<number>>(new Set())
const lightbox = ref<{ images: string[]; index: number } | null>(null)
const lightboxZoomed = ref(false)
const lightboxPan = ref({ x: 0, y: 0 })
const lightboxSwipeX = ref(0)
let lightboxReturnFocusEl: HTMLElement | null = null
let lightboxKeyListenerAttached = false
let lbPointerId: number | null = null
let lbStartX = 0
let lbStartY = 0
let lbPanOriginX = 0
let lbPanOriginY = 0
let lbAxis: 'none' | 'x' | 'y' | 'pan' = 'none'
let lbSuppressBackdropClick = false
const upOnly = ref(false)
const keywordFilter = ref('')

let listIntent = 0
let disposed = false
let observer: IntersectionObserver | null = null
let active = true

const isAuthenticated = computed(() => authStore.status === 'authenticated')
const currentUserId = computed(() => (isAuthenticated.value ? authStore.user?.userId ?? null : null))
const showComments = computed(() => settingsStore.showComments)
const showCommentBadges = computed(() => settingsStore.showCommentBadges)
const hasDraftContent = computed(() => draft.value.trim().length > 0)
const isComposerExpanded = computed(() => composerFocused.value || hasDraftContent.value)
const commentsState = computed(() => commentsStore.byVideo[props.videoId] ?? null)
const currentSort = computed<CommentSort>(() => commentsState.value?.sort ?? 'hot')
const totalCount = computed(() => commentsState.value?.total ?? 0)
const totalCountLabel = computed(() => {
  const n = totalCount.value
  if (n >= 100_000_000) return `${(n / 100_000_000).toFixed(1).replace(/\.0$/, '')}亿`
  if (n >= 10_000) return `${(n / 10_000).toFixed(1).replace(/\.0$/, '')}万`
  return String(n)
})
const status = computed(() => commentsState.value?.status ?? 'idle')
const resolvedAid = computed(() => {
  const fromProp = props.aid ?? 0
  if (fromProp > 0) return fromProp
  const fromStore = commentsState.value?.aid ?? 0
  return fromStore > 0 ? fromStore : undefined
})

const displayComments = computed<CommentModel[]>(() => {
  const state = commentsState.value
  if (!state) return []
  const result: CommentModel[] = []
  const seen = new Set<number>()
  if (state.pinned) {
    result.push(state.pinned)
    seen.add(state.pinned.rpid)
  }
  for (const item of state.items) {
    if (!seen.has(item.rpid)) {
      result.push(item)
      seen.add(item.rpid)
    }
  }
  return result
})

const normalizedAuthorMid = computed(() => (props.authorMid ?? '').trim())
const normalizedKeyword = computed(() => keywordFilter.value.trim().toLowerCase())
const showKeywordFilter = computed(() => displayComments.value.length >= 20)

function isCommentFromUp(comment: CommentModel): boolean {
  if (comment.isUp) return true
  const mid = normalizedAuthorMid.value
  return Boolean(mid && comment.memberMid === mid)
}

function matchesKeyword(comment: CommentModel, keyword: string): boolean {
  return (
    comment.message.toLowerCase().includes(keyword) ||
    comment.memberName.toLowerCase().includes(keyword)
  )
}

const filteredComments = computed<CommentModel[]>(() => {
  let list = displayComments.value
  const state = commentsState.value
  if (upOnly.value) {
    list = list.filter((item) => {
      if (isCommentFromUp(item)) return true
      if (item.repliesPreview.some(isCommentFromUp)) return true
      const loadedReplies = state?.replies[item.rpid]?.items
      return Boolean(loadedReplies?.some(isCommentFromUp))
    })
  }
  const kw = normalizedKeyword.value
  if (kw) {
    list = list.filter((item) => {
      if (matchesKeyword(item, kw)) return true
      if (item.repliesPreview.some((reply) => matchesKeyword(reply, kw))) return true
      const loadedReplies = state?.replies[item.rpid]?.items
      return Boolean(loadedReplies?.some((reply) => matchesKeyword(reply, kw)))
    })
  }
  return list
})

const hasComments = computed(() => displayComments.value.length > 0)
const isInitialLoading = computed(() => status.value === 'loading' && !hasComments.value)
const isInitialError = computed(() => status.value === 'error' && !hasComments.value)
const isEmpty = computed(
  () => (status.value === 'empty' || status.value === 'ready') && !hasComments.value,
)
const canLoadMore = computed(
  () =>
    hasComments.value &&
    Boolean(commentsState.value && !commentsState.value.isEnd) &&
    status.value !== 'error',
)

function goToLogin() {
  void router?.push('/login')
}

function openUserSpace(mid: string) {
  if (!mid) return
  void router?.push(`/space/${encodeURIComponent(mid)}`)
}

function openVideoRef(targetVideoId: string) {
  const id = targetVideoId.trim()
  if (!id || id.toLowerCase() === props.videoId.toLowerCase()) return
  emit('openVideo', id)
  void router?.push(`/video/${encodeURIComponent(id)}`)
}

function handleComposerFocusIn() {
  composerFocused.value = true
}

function handleComposerFocusOut(event: FocusEvent) {
  const form = composerFormRef.value
  const nextTarget = event.relatedTarget as Node | null
  if (form && nextTarget && form.contains(nextTarget)) return
  composerFocused.value = false
}

function autoResizeComposer() {
  const el = composerRef.value
  if (!el) return
  el.style.height = 'auto'
  if (el.scrollHeight > 0) {
    el.style.height = `${Math.min(el.scrollHeight, 220)}px`
  }
}

function insertEmoji(token: string) {
  const el = composerRef.value
  if (el && typeof el.selectionStart === 'number' && typeof el.selectionEnd === 'number') {
    const start = el.selectionStart
    const end = el.selectionEnd
    draft.value = draft.value.slice(0, start) + token + draft.value.slice(end)
    void nextTick(() => {
      autoResizeComposer()
      const cursor = start + token.length
      el.focus({ preventScroll: true })
      el.setSelectionRange(cursor, cursor)
    })
  } else {
    draft.value += token
    void nextTick(() => {
      autoResizeComposer()
      el?.focus({ preventScroll: true })
    })
  }
}

async function loadComments(sort: CommentSort = currentSort.value, append = false) {
  const id = props.videoId
  if (!id || !settingsStore.showComments) return
  const state = commentsStore.ensure(id)
  if (append && (loadingMore.value || state.isEnd)) return

  const intent = ++listIntent
  if (append) {
    loadingMore.value = true
    loadMoreError.value = ''
  } else {
    loadingMore.value = false
    loadMoreError.value = ''
    expandedRoots.value = {}
    replyTarget.value = null
    replyDraft.value = ''
    replyError.value = ''
    commentsStore.begin(id, sort, false)
  }

  try {
    const page = await services.comments.list({
      videoId: id,
      aid: resolvedAid.value,
      sort,
      next: append ? state.next : undefined,
      offset: append ? (state.nextOffset ?? undefined) : undefined,
    })
    if (disposed || intent !== listIntent || id !== props.videoId) return
    commentsStore.complete(id, page, append)
  } catch (caught) {
    if (disposed || intent !== listIntent || id !== props.videoId) return
    const msg =
      caught instanceof AppError && caught.message && caught.message !== caught.code
        ? caught.message
        : '评论加载失败，请重试。'
    if (append) {
      loadMoreError.value = msg
    } else {
      commentsStore.fail(id, msg)
    }
  } finally {
    if (intent === listIntent) {
      loadingMore.value = false
    }
  }
}

function handleSortChange(nextSort: CommentSort) {
  if (nextSort === currentSort.value && status.value === 'ready') return
  void loadComments(nextSort, false)
}

async function submitComment() {
  const message = draft.value.trim()
  if (!message || posting.value) return
  if (!isAuthenticated.value) {
    actionNotice.value = '登录后即可发表评论、点赞和回复'
    actionNoticeNeedsLogin.value = true
    return
  }

  const id = props.videoId
  posting.value = true
  postError.value = ''
  actionNotice.value = ''
  actionNoticeNeedsLogin.value = false
  try {
    const created = await services.comments.post({
      videoId: id,
      aid: resolvedAid.value,
      message,
    })
    if (disposed || id !== props.videoId) return
    commentsStore.prependPosted(id, created)
    draft.value = ''
    if (composerRef.value) composerRef.value.style.height = ''
  } catch (caught) {
    if (disposed || id !== props.videoId) return
    if (caught instanceof AppError && caught.code === 'AUTH_REQUIRED') {
      actionNotice.value = '登录后即可发表评论、点赞和回复'
      actionNoticeNeedsLogin.value = true
    } else {
      postError.value = '发表评论失败，请重试。'
    }
  } finally {
    posting.value = false
  }
}

async function handleLike(comment: CommentModel) {
  if (!isAuthenticated.value) {
    actionNotice.value = '登录后即可发表评论、点赞和回复'
    actionNoticeNeedsLogin.value = true
    return
  }
  if (likingRpids.value.has(comment.rpid)) return

  const id = props.videoId
  const nextLiked = !comment.liked
  actionNotice.value = ''
  actionNoticeNeedsLogin.value = false
  likingRpids.value = new Set(likingRpids.value).add(comment.rpid)
  commentsStore.toggleLikeOptimistic(id, comment.rpid, nextLiked)

  try {
    await services.comments.like({
      videoId: id,
      aid: resolvedAid.value,
      rpid: comment.rpid,
      liked: nextLiked,
    })
  } catch (caught) {
    commentsStore.toggleLikeOptimistic(id, comment.rpid, !nextLiked)
    if (caught instanceof AppError && caught.code === 'AUTH_REQUIRED') {
      actionNotice.value = '登录后即可发表评论、点赞和回复'
      actionNoticeNeedsLogin.value = true
    } else {
      actionNotice.value = '点赞操作失败，请重试。'
      actionNoticeNeedsLogin.value = false
    }
  } finally {
    const nextSet = new Set(likingRpids.value)
    nextSet.delete(comment.rpid)
    likingRpids.value = nextSet
  }
}

async function handleDelete(comment: CommentModel) {
  if (!isAuthenticated.value || !currentUserId.value) {
    actionNotice.value = '登录后即可发表评论、点赞和回复'
    actionNoticeNeedsLogin.value = true
    return
  }
  if (String(comment.memberMid) !== String(currentUserId.value)) return
  if (deletingRpids.value.has(comment.rpid)) return

  const id = props.videoId
  actionNotice.value = ''
  actionNoticeNeedsLogin.value = false
  deletingRpids.value = new Set(deletingRpids.value).add(comment.rpid)
  const snapshot = commentsStore.removeComment(id, comment.rpid)
  if (replyTarget.value?.parent === comment.rpid || replyTarget.value?.root === comment.rpid) {
    replyTarget.value = null
    replyDraft.value = ''
    replyError.value = ''
  }

  try {
    await services.comments.delete({
      videoId: id,
      aid: resolvedAid.value,
      rpid: comment.rpid,
    })
  } catch (caught) {
    if (snapshot) {
      commentsStore.restoreComment(id, snapshot)
    }
    if (caught instanceof AppError && caught.code === 'AUTH_REQUIRED') {
      actionNotice.value = '登录后即可发表评论、点赞和回复'
      actionNoticeNeedsLogin.value = true
    } else {
      actionNotice.value = '删除评论失败，请重试。'
      actionNoticeNeedsLogin.value = false
    }
  } finally {
    const nextSet = new Set(deletingRpids.value)
    nextSet.delete(comment.rpid)
    deletingRpids.value = nextSet
  }
}

function handleOpenReply(target: CommentReplyRequest) {
  if (!isAuthenticated.value) {
    actionNotice.value = '登录后即可发表评论、点赞和回复'
    actionNoticeNeedsLogin.value = true
    return
  }
  actionNotice.value = ''
  actionNoticeNeedsLogin.value = false
  if (replyTarget.value?.parent === target.parent) {
    replyTarget.value = null
    replyDraft.value = ''
    replyError.value = ''
    return
  }
  replyTarget.value = target
  replyDraft.value = ''
  replyError.value = ''
}

function cancelReply() {
  replyTarget.value = null
  replyDraft.value = ''
  replyError.value = ''
}

async function submitReply() {
  const target = replyTarget.value
  const raw = replyDraft.value.trim()
  if (!target || !raw || replyPosting.value) return
  if (!isAuthenticated.value) {
    actionNotice.value = '登录后即可发表评论、点赞和回复'
    actionNoticeNeedsLogin.value = true
    return
  }

  const message = formatSubReplyMessage(raw, target)
  const id = props.videoId
  replyPosting.value = true
  replyError.value = ''
  try {
    const created = await services.comments.post({
      videoId: id,
      aid: resolvedAid.value,
      message,
      root: target.root,
      parent: target.parent,
    })
    if (disposed || id !== props.videoId) return
    const rootComment = displayComments.value.find((item) => item.rpid === target.root)
    const needsExpand = Boolean(
      rootComment &&
        rootComment.repliesPreview.length >= 3 &&
        !expandedRoots.value[target.root],
    )
    commentsStore.prependPosted(id, created)
    if (needsExpand) {
      handleExpandReplies(target.root)
    }
    replyTarget.value = null
    replyDraft.value = ''
  } catch (caught) {
    if (disposed || id !== props.videoId) return
    if (caught instanceof AppError && caught.code === 'AUTH_REQUIRED') {
      actionNotice.value = '登录后即可发表评论、点赞和回复'
      actionNoticeNeedsLogin.value = true
    } else {
      replyError.value = '回复发送失败，请重试。'
    }
  } finally {
    replyPosting.value = false
  }
}

async function loadRepliesPage(rootRpid: number, page: number, append: boolean) {
  const id = props.videoId
  commentsStore.beginReplies(id, rootRpid)
  try {
    const result = await services.comments.replies({
      videoId: id,
      aid: resolvedAid.value,
      root: rootRpid,
      page,
      pageSize: 10,
    })
    if (disposed || id !== props.videoId) return
    commentsStore.completeReplies(id, rootRpid, result, append)
  } catch {
    if (disposed || id !== props.videoId) return
    commentsStore.failReplies(id, rootRpid, '加载回复失败，请重试。')
  }
}

function handleExpandReplies(rootRpid: number) {
  expandedRoots.value = { ...expandedRoots.value, [rootRpid]: true }
  void loadRepliesPage(rootRpid, 1, false)
}

function handleLoadMoreReplies(rootRpid: number) {
  const sub = commentsState.value?.replies[rootRpid]
  if (sub?.loading || !sub?.hasMore) return
  void loadRepliesPage(rootRpid, (sub?.page ?? 0) + 1, true)
}

function handleCollapseReplies(rootRpid: number) {
  expandedRoots.value = { ...expandedRoots.value, [rootRpid]: false }
}

function disconnectObserver() {
  observer?.disconnect()
  observer = null
}

function setupObserver() {
  disconnectObserver()
  const el = loadMoreSentinel.value
  if (!el || !active || typeof IntersectionObserver === 'undefined') return
  observer = new IntersectionObserver(
    (entries) => {
      if (
        active &&
        entries.some((entry) => entry.isIntersecting) &&
        canLoadMore.value &&
        !loadingMore.value &&
        !loadMoreError.value
      ) {
        void loadComments(currentSort.value, true)
      }
    },
    { rootMargin: '240px 0px' },
  )
  observer.observe(el)
}

watch(loadMoreSentinel, () => {
  setupObserver()
})

watch(
  [() => props.videoId, showComments] as const,
  ([id, enabled], prev) => {
    const videoChanged = !prev || prev[0] !== id
    if (videoChanged) {
      draft.value = ''
      composerFocused.value = false
      postError.value = ''
      actionNotice.value = ''
      actionNoticeNeedsLogin.value = false
      replyTarget.value = null
      replyDraft.value = ''
      replyError.value = ''
      expandedRoots.value = {}
      closeLightbox(false)
      upOnly.value = false
      keywordFilter.value = ''
    }
    if (!id || !enabled) {
      disconnectObserver()
      if (commentsStore.activeVideoId === id) {
        commentsStore.setActiveVideo(null)
      }
      return
    }
    if (active) {
      commentsStore.setActiveVideo(id)
    }
    const existing = commentsStore.byVideo[id]
    if (!existing || existing.status === 'idle' || existing.status === 'error') {
      void loadComments(existing?.sort ?? 'hot', false)
    }
  },
  { immediate: true },
)

onActivated(() => {
  active = true
  if (props.videoId && showComments.value) {
    commentsStore.setActiveVideo(props.videoId)
  }
  setupObserver()
})

const LIGHTBOX_EDGE_GUARD_PX = 28
const LIGHTBOX_SWIPE_LOCK_PX = 10
const LIGHTBOX_SWIPE_THRESHOLD_PX = 48
const LIGHTBOX_SWIPE_RATIO = 1.3
const LIGHTBOX_PAN_LIMIT_PX = 320

const lightboxCurrentSrc = computed(() =>
  lightbox.value ? (lightbox.value.images[lightbox.value.index] ?? '') : '',
)
const lightboxCount = computed(() => lightbox.value?.images.length ?? 0)
const lightboxIsMulti = computed(() => lightboxCount.value > 1)
const lightboxCanPrev = computed(() => Boolean(lightbox.value && lightbox.value.index > 0))
const lightboxCanNext = computed(() =>
  Boolean(lightbox.value && lightbox.value.index < lightbox.value.images.length - 1),
)

const lightboxImageStyle = computed((): Record<string, string> => {
  if (lightboxZoomed.value) {
    return {
      transform: `translate3d(${lightboxPan.value.x}px, ${lightboxPan.value.y}px, 0) scale(2)`,
    }
  }
  if (lightboxSwipeX.value !== 0) {
    return {
      transform: `translate3d(${lightboxSwipeX.value}px, 0, 0)`,
    }
  }
  return {}
})

function prefersReducedMotion(): boolean {
  return (
    typeof window !== 'undefined' &&
    typeof window.matchMedia === 'function' &&
    window.matchMedia('(prefers-reduced-motion: reduce)').matches
  )
}

function resetLightboxGesture() {
  lbPointerId = null
  lbAxis = 'none'
  lightboxSwipeX.value = 0
}

function attachLightboxKeyListener() {
  if (lightboxKeyListenerAttached || typeof window === 'undefined') return
  window.addEventListener('keydown', onLightboxKeydown, true)
  lightboxKeyListenerAttached = true
}

function detachLightboxKeyListener() {
  if (!lightboxKeyListenerAttached || typeof window === 'undefined') return
  window.removeEventListener('keydown', onLightboxKeydown, true)
  lightboxKeyListenerAttached = false
}

function openLightbox(payload: CommentImagePreviewRequest) {
  const images = payload.images.filter((url) => typeof url === 'string' && url.trim().length > 0)
  if (!images.length) return
  const safeIndex = Math.max(0, Math.min(payload.index, images.length - 1))
  lightboxReturnFocusEl =
    payload.triggerEl ?? (typeof document !== 'undefined' ? (document.activeElement as HTMLElement | null) : null)
  lightboxZoomed.value = false
  lightboxPan.value = { x: 0, y: 0 }
  resetLightboxGesture()
  lbSuppressBackdropClick = false
  lightbox.value = { images, index: safeIndex }
  attachLightboxKeyListener()
}

function closeLightbox(restoreFocus = true) {
  if (!lightbox.value && !lightboxKeyListenerAttached) return
  detachLightboxKeyListener()
  lightbox.value = null
  lightboxZoomed.value = false
  lightboxPan.value = { x: 0, y: 0 }
  resetLightboxGesture()
  const returnEl = lightboxReturnFocusEl
  lightboxReturnFocusEl = null
  if (restoreFocus && returnEl && returnEl.isConnected) {
    void nextTick(() => {
      returnEl.focus()
    })
  }
}

function stepLightbox(delta: -1 | 1) {
  const current = lightbox.value
  if (!current) return
  const nextIndex = current.index + delta
  if (nextIndex < 0 || nextIndex >= current.images.length) return
  lightboxZoomed.value = false
  lightboxPan.value = { x: 0, y: 0 }
  resetLightboxGesture()
  lightbox.value = { ...current, index: nextIndex }
}

function toggleLightboxZoom() {
  if (!lightbox.value) return
  lightboxZoomed.value = !lightboxZoomed.value
  lightboxPan.value = { x: 0, y: 0 }
  resetLightboxGesture()
}

function onLightboxKeydown(event: KeyboardEvent) {
  if (!lightbox.value) return
  if (event.key === 'Escape') {
    event.preventDefault()
    event.stopImmediatePropagation()
    closeLightbox(true)
    return
  }
  if (event.key === 'ArrowLeft') {
    event.preventDefault()
    event.stopImmediatePropagation()
    stepLightbox(-1)
    return
  }
  if (event.key === 'ArrowRight') {
    event.preventDefault()
    event.stopImmediatePropagation()
    stepLightbox(1)
    return
  }
  if ([' ', 'f', 'F', 'm', 'M', 'ArrowUp', 'ArrowDown'].includes(event.key)) {
    event.stopImmediatePropagation()
  }
}

function onLightboxBackdropClick() {
  if (lbSuppressBackdropClick) {
    lbSuppressBackdropClick = false
    return
  }
  closeLightbox(true)
}

function onLightboxStagePointerDown(event: PointerEvent) {
  if (!lightbox.value) return
  if (event.pointerType === 'mouse' && event.button !== 0) return
  if (lightboxZoomed.value) {
    lbPointerId = event.pointerId
    lbStartX = event.clientX
    lbStartY = event.clientY
    lbPanOriginX = lightboxPan.value.x
    lbPanOriginY = lightboxPan.value.y
    lbAxis = 'pan'
    lbSuppressBackdropClick = false
    return
  }
  if (!lightboxIsMulti.value) return
  const viewportW = typeof window !== 'undefined' ? window.innerWidth : 0
  if (
    viewportW > 0 &&
    (event.clientX < LIGHTBOX_EDGE_GUARD_PX || event.clientX > viewportW - LIGHTBOX_EDGE_GUARD_PX)
  ) {
    return
  }
  lbPointerId = event.pointerId
  lbStartX = event.clientX
  lbStartY = event.clientY
  lbAxis = 'none'
  lbSuppressBackdropClick = false
  lightboxSwipeX.value = 0
}

function onLightboxStagePointerMove(event: PointerEvent) {
  if (lbPointerId === null || event.pointerId !== lbPointerId) return
  const dx = event.clientX - lbStartX
  const dy = event.clientY - lbStartY
  if (lbAxis === 'pan') {
    if (Math.hypot(dx, dy) > 4) lbSuppressBackdropClick = true
    lightboxPan.value = {
      x: Math.max(-LIGHTBOX_PAN_LIMIT_PX, Math.min(LIGHTBOX_PAN_LIMIT_PX, Math.round(lbPanOriginX + dx))),
      y: Math.max(-LIGHTBOX_PAN_LIMIT_PX, Math.min(LIGHTBOX_PAN_LIMIT_PX, Math.round(lbPanOriginY + dy))),
    }
    return
  }
  if (lbAxis === 'none') {
    if (Math.hypot(dx, dy) < LIGHTBOX_SWIPE_LOCK_PX) return
    if (Math.abs(dx) > Math.abs(dy) * LIGHTBOX_SWIPE_RATIO) {
      lbAxis = 'x'
      lbSuppressBackdropClick = true
    } else {
      lbAxis = 'y'
      return
    }
  }
  if (lbAxis !== 'x') return
  lightboxSwipeX.value = prefersReducedMotion() ? 0 : Math.max(-96, Math.min(96, Math.round(dx * 0.45)))
}

function onLightboxStagePointerUp(event: PointerEvent) {
  if (lbPointerId === null || event.pointerId !== lbPointerId) return
  const dx = event.clientX - lbStartX
  const dy = event.clientY - lbStartY
  const mode = lbAxis
  resetLightboxGesture()
  if (mode !== 'x' || lightboxZoomed.value) return
  if (Math.abs(dx) >= LIGHTBOX_SWIPE_THRESHOLD_PX && Math.abs(dx) > Math.abs(dy) * LIGHTBOX_SWIPE_RATIO) {
    if (dx <= -LIGHTBOX_SWIPE_THRESHOLD_PX) stepLightbox(1)
    else if (dx >= LIGHTBOX_SWIPE_THRESHOLD_PX) stepLightbox(-1)
  }
}

function onLightboxStagePointerCancel(event: PointerEvent) {
  if (lbPointerId === null || event.pointerId !== lbPointerId) return
  resetLightboxGesture()
}

const removeLightboxBack = registerBackHandler(() => {
  if (!lightbox.value) return false
  closeLightbox(true)
  return true
})

onDeactivated(() => {
  active = false
  closeLightbox(false)
  disconnectObserver()
  if (commentsStore.activeVideoId === props.videoId) {
    commentsStore.setActiveVideo(null)
  }
})

onBeforeUnmount(() => {
  disposed = true
  active = false
  listIntent++
  closeLightbox(false)
  removeLightboxBack()
  disconnectObserver()
  if (commentsStore.activeVideoId === props.videoId) {
    commentsStore.setActiveVideo(null)
  }
})
</script>

<template>
  <section v-if="showComments" class="comment-section" aria-label="评论区">
    <header class="section-header">
      <h2>评论 <span class="count">{{ totalCountLabel }}</span></h2>
      <div class="header-controls">
        <div class="sort-tabs" role="tablist" aria-label="评论排序">
          <button
            v-for="option in SORT_OPTIONS"
            :key="option.value"
            type="button"
            role="tab"
            class="sort-tab"
            :class="{ 'is-active': currentSort === option.value }"
            :aria-selected="currentSort === option.value"
            @click="handleSortChange(option.value)"
          >
            {{ option.label }}
          </button>
        </div>
        <span class="controls-divider" aria-hidden="true" />
        <button
          type="button"
          class="sort-tab up-only-tab"
          :class="{ 'is-active': upOnly }"
          :aria-pressed="upOnly"
          data-testid="comment-up-only-toggle"
          @click="upOnly = !upOnly"
        >
          只看 UP 主
        </button>
      </div>
    </header>

    <form
      v-if="isAuthenticated"
      ref="composerFormRef"
      class="composer"
      :class="{ 'has-content': hasDraftContent, 'is-expanded': isComposerExpanded }"
      @focusin="handleComposerFocusIn"
      @focusout="handleComposerFocusOut"
      @submit.prevent="submitComment"
    >
      <textarea
        ref="composerRef"
        v-model="draft"
        class="composer-input"
        rows="1"
        placeholder="发一条友善的评论..."
        aria-label="发表评论"
        :disabled="posting"
        @input="autoResizeComposer"
        @keydown.ctrl.enter.prevent="submitComment"
        @keydown.meta.enter.prevent="submitComment"
      />
      <div class="composer-bar">
        <UiPopover label="选择表情" class="emoji-popover">
          <template #trigger><Smile /></template>
          <div class="emoji-grid" role="group" aria-label="快捷表情">
            <button
              v-for="token in QUICK_EMOJIS"
              :key="token"
              type="button"
              class="emoji-option"
              @click="insertEmoji(token)"
            >
              {{ token }}
            </button>
          </div>
        </UiPopover>
        <UiButton
          type="submit"
          class="primary submit-btn"
          :loading="posting"
          :disabled="!hasDraftContent || posting"
        >
          发送
        </UiButton>
      </div>
      <UiInlineMessage v-if="postError" error>{{ postError }}</UiInlineMessage>
    </form>

    <div v-else class="login-prompt">
      <span>登录后即可发表评论、点赞和回复</span>
      <UiButton class="text-button login-cta" @click="goToLogin">去登录</UiButton>
    </div>

    <div v-if="actionNotice" class="action-notice" role="status">
      <span>{{ actionNotice }}</span>
      <UiButton v-if="actionNoticeNeedsLogin" class="text-button notice-login-btn" @click="goToLogin">
        去登录
      </UiButton>
    </div>

    <div v-if="isInitialLoading" class="skeleton-list" aria-busy="true">
      <div v-for="i in 4" :key="i" class="skeleton-row">
        <UiSkeleton width="2.25rem" height="2.25rem" class="skeleton-avatar" label="正在加载评论" />
        <div class="skeleton-body">
          <UiSkeleton :lines="3" label="正在加载评论内容" />
        </div>
      </div>
    </div>

    <div v-else-if="isInitialError" class="error-state" role="alert">
      <p>{{ commentsState?.error ?? '评论加载失败，请重试。' }}</p>
      <UiButton @click="loadComments(currentSort, false)">
        <RotateCcw />
        <span>重试</span>
      </UiButton>
    </div>

    <UiEmptyState v-else-if="isEmpty">
      暂无评论，来抢个沙发吧
    </UiEmptyState>

    <div v-else class="comment-list">
      <div v-if="showKeywordFilter" class="comment-filter-bar">
        <Search class="filter-icon" aria-hidden="true" />
        <input
          v-model="keywordFilter"
          type="search"
          class="comment-filter-input"
          placeholder="筛选已加载评论…"
          aria-label="筛选已加载评论"
          data-testid="comment-keyword-filter"
        />
        <button
          v-if="keywordFilter"
          type="button"
          class="filter-clear-btn"
          aria-label="清空评论筛选"
          @click="keywordFilter = ''"
        >
          <X />
        </button>
      </div>

      <p v-if="filteredComments.length === 0" class="filter-empty" data-testid="comment-filter-empty">
        {{ upOnly && !normalizedKeyword ? '已加载评论中暂无 UP 主发言' : '已加载评论中暂无匹配结果' }}
      </p>

      <CommentItem
        v-for="item in filteredComments"
        :key="item.rpid"
        :comment="item"
        :sub-replies="commentsState?.replies[item.rpid] ?? null"
        :expanded="Boolean(expandedRoots[item.rpid])"
        :active-reply-parent="replyTarget?.parent ?? null"
        :reply-draft="replyDraft"
        :reply-posting="replyPosting"
        :reply-error="replyError"
        :liking-rpids="likingRpids"
        :deleting-rpids="deletingRpids"
        :current-user-id="currentUserId"
        :show-badges="showCommentBadges"
        @seek="emit('seek', $event)"
        @like="handleLike"
        @delete="handleDelete"
        @reply="handleOpenReply"
        @cancel-reply="cancelReply"
        @update:reply-draft="replyDraft = $event"
        @submit-reply="submitReply"
        @expand-replies="handleExpandReplies"
        @load-more-replies="handleLoadMoreReplies"
        @collapse-replies="handleCollapseReplies"
        @open-user="openUserSpace"
        @open-video="openVideoRef"
        @preview-image="openLightbox($event)"
      />

      <div v-if="loadMoreError" class="load-more-error">
        <UiInlineMessage error>{{ loadMoreError }}</UiInlineMessage>
        <UiButton @click="loadComments(currentSort, true)">重试加载</UiButton>
      </div>

      <div v-if="canLoadMore" ref="loadMoreSentinel" class="load-more-row">
        <UiButton
          class="text-button load-more-btn"
          :loading="loadingMore"
          :disabled="loadingMore"
          @click="loadComments(currentSort, true)"
        >
          加载更多评论
        </UiButton>
      </div>
      <p v-else-if="hasComments && commentsState?.isEnd" class="list-end">没有更多评论了</p>
    </div>

    <Transition name="dialog-motion">
      <div
        v-if="lightbox"
        class="comment-lightbox"
        role="dialog"
        aria-modal="true"
        aria-label="评论图片预览"
        data-testid="comment-lightbox"
        @click="onLightboxBackdropClick"
      >
        <header class="lightbox-topbar" @click.stop>
          <span
            v-if="lightboxIsMulti"
            class="lightbox-counter"
            data-testid="lightbox-counter"
          >
            {{ lightbox.index + 1 }} / {{ lightboxCount }}
          </span>
          <span v-else class="lightbox-counter-spacer" aria-hidden="true" />
          <div class="lightbox-actions">
            <button
              type="button"
              class="lightbox-ctrl-btn"
              :aria-label="lightboxZoomed ? '还原图片' : '放大图片'"
              :aria-pressed="lightboxZoomed"
              data-testid="lightbox-zoom-btn"
              @click="toggleLightboxZoom"
            >
              <ZoomOut v-if="lightboxZoomed" aria-hidden="true" />
              <ZoomIn v-else aria-hidden="true" />
            </button>
            <button
              type="button"
              class="lightbox-ctrl-btn"
              aria-label="关闭图片预览"
              data-testid="lightbox-close-btn"
              @click="closeLightbox(true)"
            >
              <X aria-hidden="true" />
            </button>
          </div>
        </header>

        <div
          class="lightbox-stage"
          :class="{ 'is-zoomed': lightboxZoomed }"
          data-testid="lightbox-stage"
          @pointerdown="onLightboxStagePointerDown"
          @pointermove="onLightboxStagePointerMove"
          @pointerup="onLightboxStagePointerUp"
          @pointercancel="onLightboxStagePointerCancel"
        >
          <button
            v-if="lightboxIsMulti"
            type="button"
            class="lightbox-nav-btn is-prev"
            aria-label="上一张图片"
            data-testid="lightbox-prev"
            :disabled="!lightboxCanPrev"
            @click.stop="stepLightbox(-1)"
          >
            <ChevronLeft aria-hidden="true" />
          </button>

          <img
            :src="lightboxCurrentSrc"
            alt="评论原图"
            class="lightbox-image"
            :class="{ 'is-zoomed': lightboxZoomed }"
            :style="lightboxImageStyle"
            draggable="false"
            @click.stop
            @dblclick.stop="toggleLightboxZoom"
          />

          <button
            v-if="lightboxIsMulti"
            type="button"
            class="lightbox-nav-btn is-next"
            aria-label="下一张图片"
            data-testid="lightbox-next"
            :disabled="!lightboxCanNext"
            @click.stop="stepLightbox(1)"
          >
            <ChevronRight aria-hidden="true" />
          </button>
        </div>
      </div>
    </Transition>
  </section>
</template>

<style scoped>
.comment-section {
  display: grid;
  gap: .85rem;
  margin-top: 1.5rem;
}

.section-header {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  justify-content: space-between;
  gap: .75rem;
  border-bottom: 1px solid var(--line);
}

.section-header h2 {
  display: inline-flex;
  align-items: baseline;
  gap: .4rem;
  font-size: .95rem;
  font-weight: 600;
}

.section-header .count {
  font-size: .8rem;
  font-weight: 400;
  color: var(--muted);
  font-variant-numeric: tabular-nums;
}

.header-controls {
  display: flex;
  align-items: center;
  gap: .85rem;
  flex-shrink: 0;
}

.controls-divider {
  width: 1px;
  height: .85rem;
  background: var(--line);
  flex-shrink: 0;
}

.sort-tabs {
  display: flex;
  align-items: center;
  gap: .85rem;
}

.sort-tab {
  position: relative;
  display: inline-flex;
  align-items: center;
  min-height: 2.5rem;
  padding: .45rem 0;
  border: 0;
  border-radius: 0;
  background: transparent;
  color: var(--muted);
  font-size: .82rem;
  font-weight: 450;
  white-space: nowrap;
  transition: color var(--motion-duration) var(--motion-easing);
}

.sort-tab:hover {
  background: transparent;
  color: var(--ink);
}

.sort-tab:active:not(:disabled) {
  background: var(--soft);
  opacity: .78;
}

.sort-tab.is-active {
  color: var(--ink);
  font-weight: 550;
}

.sort-tab::after {
  content: '';
  position: absolute;
  left: 0;
  right: 0;
  bottom: -1px;
  height: 1.5px;
  background: var(--ink);
  transform: scaleX(0);
  transform-origin: center;
  transition: transform var(--motion-duration) var(--motion-easing);
}

.sort-tab.is-active::after {
  transform: scaleX(1);
}

.composer {
  display: grid;
  gap: 0;
}

.composer-input {
  display: block;
  width: 100%;
  min-width: 0;
  min-height: 2.6rem;
  padding: .6rem 0;
  border: 0;
  border-bottom: 1px solid var(--line);
  border-radius: 0;
  background: transparent;
  color: var(--ink);
  font: inherit;
  font-size: .88rem;
  line-height: 1.55;
  resize: none;
  transition: border-color var(--motion-duration) var(--motion-easing);
}

.composer-input:focus {
  outline: none;
  border-bottom-color: var(--ink);
}

.composer:focus-within .composer-input,
.composer.has-content .composer-input,
.composer.is-expanded .composer-input {
  min-height: 3.75rem;
  resize: vertical;
  border-bottom-color: var(--ink);
}

.composer-bar {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: .75rem;
  max-height: 0;
  opacity: 0;
  overflow: hidden;
  margin-top: 0;
  transition: max-height var(--motion-duration) var(--motion-easing), opacity var(--motion-duration) var(--motion-easing), margin-top var(--motion-duration) var(--motion-easing);
}

.composer:focus-within .composer-bar,
.composer.has-content .composer-bar,
.composer.is-expanded .composer-bar {
  max-height: 4.5rem;
  opacity: 1;
  overflow: visible;
  margin-top: .55rem;
}

.emoji-popover :deep(.ui-popover-content) {
  left: 0;
  right: auto;
  min-width: 15.5rem;
  padding: .45rem;
}

.emoji-grid {
  display: grid;
  grid-template-columns: repeat(3, minmax(0, 1fr));
  gap: .25rem;
}

.emoji-popover :deep(.emoji-option) {
  width: 100%;
  min-height: 2.25rem;
  padding: .25rem .4rem;
  border: 1px solid transparent;
  border-radius: var(--ui-radius, .25rem);
  background: transparent;
  color: var(--ink);
  font-size: .76rem;
  justify-content: center;
  text-align: center;
}

.emoji-popover :deep(.emoji-option:hover) {
  background: var(--soft);
  border-color: var(--line);
}

.submit-btn {
  font-size: .84rem;
  min-height: 2.5rem;
  padding: .35rem .95rem;
}

.login-prompt {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  justify-content: space-between;
  gap: .75rem;
  padding: .5rem 0;
  border-bottom: 1px solid var(--line);
  background: transparent;
  color: var(--muted);
  font-size: .84rem;
}

.login-cta {
  min-height: 2.5rem;
  padding: .35rem .45rem;
  color: var(--ink);
  font-weight: 550;
}

.action-notice {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  justify-content: space-between;
  gap: .6rem;
  padding: .45rem 0;
  border-bottom: 1px solid var(--line);
  background: transparent;
  color: var(--muted);
  font-size: .8rem;
}

.notice-login-btn {
  min-height: 2.5rem;
  padding: .25rem .45rem;
  color: var(--ink);
  font-weight: 550;
  font-size: .8rem;
}

.skeleton-list {
  display: grid;
}

.skeleton-row {
  display: grid;
  grid-template-columns: 2.25rem minmax(0, 1fr);
  gap: .75rem;
  padding: 1rem 0;
  border-bottom: 1px solid var(--line);
}

.skeleton-avatar :deep(.ui-skeleton-line) {
  border-radius: 50%;
}

.skeleton-body {
  min-width: 0;
}

.error-state {
  display: grid;
  justify-items: center;
  gap: .75rem;
  padding: 2rem 1rem;
  color: var(--muted);
  font-size: .85rem;
  text-align: center;
}

.comment-filter-bar {
  display: flex;
  align-items: center;
  gap: .45rem;
  border-bottom: 1px solid var(--line);
  padding-bottom: .15rem;
  margin-bottom: .25rem;
}

.comment-filter-bar:focus-within {
  border-bottom-color: var(--ink);
}

.filter-icon {
  width: .88rem;
  height: .88rem;
  color: var(--muted);
  flex-shrink: 0;
}

.comment-filter-input {
  flex: 1;
  min-width: 0;
  min-height: 2.5rem;
  padding: .35rem 0;
  border: 0;
  border-radius: 0;
  background: transparent;
  color: var(--ink);
  font: inherit;
  font-size: .82rem;
}

.comment-filter-input:focus {
  outline: none;
}

.comment-filter-input::placeholder {
  color: var(--muted);
}

.filter-clear-btn {
  display: inline-flex;
  align-items: center;
  justify-content: center;
  width: 2.5rem;
  min-width: 2.5rem;
  min-height: 2.5rem;
  padding: 0;
  border: 0;
  border-radius: var(--ui-radius, .25rem);
  background: transparent;
  color: var(--muted);
  cursor: pointer;
}

.filter-clear-btn:hover {
  background: var(--soft);
  color: var(--ink);
}

.filter-clear-btn svg {
  width: .85rem;
  height: .85rem;
}

.filter-empty {
  margin: 0;
  padding: 1.75rem 0;
  color: var(--muted);
  font-size: .84rem;
  text-align: center;
}

.comment-list {
  display: grid;
  contain: layout style;
}

.comment-list > :deep(.comment-item) {
  content-visibility: auto;
  contain-intrinsic-size: auto 6.5rem;
  overflow-clip-margin: 6px;
}

.load-more-error {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  justify-content: space-between;
  gap: .5rem;
  padding-top: 1rem;
}

.load-more-row {
  display: flex;
  justify-content: center;
  padding-top: 1rem;
}

.load-more-btn {
  min-height: 2.5rem;
  padding: .4rem 1rem;
  color: var(--ink);
}

.list-end {
  padding-top: 1rem;
  color: var(--muted);
  font-size: .78rem;
  text-align: center;
}

.comment-lightbox {
  position: fixed;
  inset: 0;
  z-index: 80;
  display: grid;
  grid-template-rows: auto minmax(0, 1fr);
  background: rgba(10, 10, 10, .94);
  color: #f5f5f5;
  overscroll-behavior: contain;
}

.lightbox-topbar {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: .75rem;
  padding: max(.75rem, env(safe-area-inset-top, 0px)) 1rem .5rem;
}

.lightbox-counter {
  font-size: .84rem;
  color: rgba(255, 255, 255, .88);
  font-variant-numeric: tabular-nums;
}

.lightbox-counter-spacer {
  width: 1px;
  height: 1px;
}

.lightbox-actions {
  display: inline-flex;
  align-items: center;
  gap: .25rem;
}

.lightbox-ctrl-btn {
  display: inline-flex;
  align-items: center;
  justify-content: center;
  width: 2.75rem;
  height: 2.75rem;
  min-width: 2.75rem;
  min-height: 2.75rem;
  padding: 0;
  border: 0;
  border-radius: var(--ui-radius, .25rem);
  background: transparent;
  color: rgba(255, 255, 255, .88);
  cursor: pointer;
}

.lightbox-ctrl-btn:hover {
  background: rgba(255, 255, 255, .12);
  color: #ffffff;
}

.lightbox-ctrl-btn:active {
  background: rgba(255, 255, 255, .18);
  opacity: .78;
}

.lightbox-ctrl-btn svg {
  width: 1.15rem;
  height: 1.15rem;
}

.lightbox-stage {
  position: relative;
  display: grid;
  place-items: center;
  min-height: 0;
  overflow: hidden;
  padding: .5rem 1rem max(1rem, env(safe-area-inset-bottom, 0px));
  touch-action: pan-y;
}

.lightbox-stage.is-zoomed {
  touch-action: none;
  cursor: grab;
}

.lightbox-stage.is-zoomed:active {
  cursor: grabbing;
}

.lightbox-image {
  display: block;
  max-width: min(94vw, 68rem);
  max-height: calc(100dvh - 5.5rem);
  border-radius: var(--ui-radius, .25rem);
  object-fit: contain;
  user-select: none;
  transition: transform var(--motion-duration, 160ms) var(--motion-easing, ease);
}

.lightbox-image.is-zoomed {
  cursor: zoom-out;
}

.lightbox-nav-btn {
  position: absolute;
  top: 50%;
  z-index: 2;
  transform: translateY(-50%);
  display: inline-flex;
  align-items: center;
  justify-content: center;
  width: 2.75rem;
  height: 2.75rem;
  min-width: 2.75rem;
  min-height: 2.75rem;
  padding: 0;
  border: 0;
  border-radius: var(--ui-radius, .25rem);
  background: rgba(255, 255, 255, .08);
  color: rgba(255, 255, 255, .82);
  cursor: pointer;
}

.lightbox-nav-btn.is-prev {
  left: 1rem;
}

.lightbox-nav-btn.is-next {
  right: 1rem;
}

.lightbox-nav-btn:hover:not(:disabled) {
  background: rgba(255, 255, 255, .16);
  color: #ffffff;
}

.lightbox-nav-btn:active:not(:disabled) {
  opacity: .72;
}

.lightbox-nav-btn:disabled {
  opacity: .24;
  cursor: default;
}

.lightbox-nav-btn svg {
  width: 1.25rem;
  height: 1.25rem;
}

@media (hover: none), (max-width: 639px) {
  .lightbox-nav-btn {
    display: none;
  }
}

@media (prefers-reduced-motion: reduce) {
  .lightbox-image {
    transition: none;
  }
}

@media (max-width: 600px) {
  .sort-tab,
  .submit-btn,
  .login-cta,
  .notice-login-btn,
  .comment-filter-input,
  .filter-clear-btn {
    min-height: 2.75rem;
  }

  .filter-clear-btn {
    width: 2.75rem;
    min-width: 2.75rem;
  }

  .comment-list > :deep(.comment-item) {
    contain-intrinsic-size: auto 7.5rem;
  }
}

@media (max-width: 360px) {
  .section-header {
    gap: .4rem;
  }

  .section-header h2 {
    font-size: .86rem;
    gap: .25rem;
  }

  .section-header .count {
    font-size: .74rem;
  }

  .header-controls,
  .sort-tabs {
    gap: .5rem;
  }

  .sort-tab {
    font-size: .78rem;
  }
}
</style>
