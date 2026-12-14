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
import { CornerDownRight, Info, MessageSquareOff, RotateCcw, SendHorizontal, Smile, X } from '@lucide/vue'
import ImageGalleryLightbox from '@/components/media/ImageGalleryLightbox.vue'
import BiliEmotePicker from '@/components/comments/BiliEmotePicker.vue'
import CommentItem, {
  type CommentImagePreviewRequest,
} from '@/components/comments/CommentItem.vue'
import {
  UiButton,
  UiEmptyState,
  UiIconButton,
  UiInlineMessage,
  UiPopover,
  UiSkeleton,
} from '@/components/ui'
import { useServices } from '@/services/context'
import {
  findClosestScrollSurface,
  scrollElementIntoClosestSurface,
  scrollElementWithinContainer,
} from '@/utils/scrollSurface'
import { useAuthStore } from '@/stores/auth'
import { useBlocklistStore } from '@/stores/blocklist'
import { buildCommentCacheKey, type SubRepliesState, useCommentsStore } from '@/stores/comments'
import { useSettingsStore } from '@/stores/settings'
import { AppError } from '@/types/app'
import { humanizeAppError, isTerminalCommentError } from '@/utils/errorMessage'
import type { CommentModel, CommentSort, CommentTargetInput } from '@/types/comments'

const SORT_OPTIONS: ReadonlyArray<{ value: CommentSort; label: string }> = [
  { value: 'hot', label: '按热度' },
  { value: 'time', label: '按时间' },
]

const props = defineProps<{
  videoId?: string
  aid?: number | null
  oid?: string | null
  oidStr?: string | null
  replyType?: number
  authorMid?: string | null
  focusRpid?: number | string | null
  focusRootRpid?: number | string | null
  hideHeading?: boolean
  hideSort?: boolean
  forceShow?: boolean
  commentsDisabled?: boolean
  deferLoad?: boolean
}>()

const emit = defineEmits<{
  seek: [ms: number]
  openVideo: [videoId: string]
  commentCountDelta: [delta: number]
  navigateAway: []
  dismissFocus: []
  clearFocus: []
}>()

const services = useServices()
const commentsStore = useCommentsStore()
const authStore = useAuthStore()
const blocklistStore = useBlocklistStore()
const settingsStore = useSettingsStore()
const router = inject(routerKey, undefined)

const sectionRef = ref<HTMLElement | null>(null)
const composerFormRef = ref<HTMLFormElement | null>(null)
const composerRef = ref<HTMLTextAreaElement | null>(null)
const emojiPopoverRef = ref<{ reposition: () => void } | null>(null)
const loadMoreSentinel = ref<HTMLElement | null>(null)
const draft = ref('')
const composerFocused = ref(false)
const posting = ref(false)
const postError = ref('')
const loadingMore = ref(false)
const loadMoreError = ref('')
const terminalError = ref(false)
const actionNotice = ref('')
const actionNoticeNeedsLogin = ref(false)
const replyTarget = ref<CommentReplyRequest | null>(null)
const replyDraft = ref('')
const replyPosting = ref(false)
const replyError = ref('')
const expandedRoots = ref<Record<number, boolean>>({})
const likingRpids = ref<Set<number>>(new Set())
const deletingRpids = ref<Set<number>>(new Set())
const lightboxOpen = ref(false)
const lightboxImages = ref<string[]>([])
const lightboxIndex = ref(0)
const lightboxReturnFocusEl = ref<HTMLElement | null>(null)

const activeHighlightRpid = ref<number | null>(null)
const focusingTarget = ref(false)
const locatedState = ref<'idle' | 'loading' | 'ready' | 'missing'>('idle')
const locatedRoot = ref<CommentModel | null>(null)
const locatedReplies = ref<SubRepliesState | null>(null)
const locatedExpanded = ref(true)
const dismissedFocusSignature = ref('')
const resolvedFocusSignature = ref('')

let listIntent = 0
let focusRequestVersion = 0
let focusHighlightTimer: ReturnType<typeof setTimeout> | null = null
let focusVerifyRafId: number | null = null
let focusVerifyTimer: ReturnType<typeof setTimeout> | null = null
let disposed = false
let observer: IntersectionObserver | null = null
let active = true

const isAuthenticated = computed(() => authStore.status === 'authenticated')
const currentUserId = computed(() => (isAuthenticated.value ? authStore.user?.userId ?? null : null))
const showComments = computed(() => Boolean(props.forceShow) || settingsStore.showComments)
const showCommentBadges = computed(() => settingsStore.showCommentBadges)
const hasDraftContent = computed(() => draft.value.trim().length > 0)
const isComposerExpanded = computed(() => composerFocused.value || hasDraftContent.value)
function parsePositiveRpid(raw: number | string | null | undefined): number | null {
  if (typeof raw === 'number') {
    return Number.isSafeInteger(raw) && raw > 0 ? raw : null
  }
  if (typeof raw === 'string') {
    const trimmed = raw.trim()
    if (!/^[1-9]\d*$/.test(trimmed)) return null
    const parsed = Number(trimmed)
    return Number.isSafeInteger(parsed) && parsed > 0 ? parsed : null
  }
  return null
}

const normalizedOid = computed(() => {
  const raw = props.oidStr?.trim() || props.oid?.trim() || ''
  return raw.length > 0 ? raw : null
})
const parsedFocusRpid = computed(() => parsePositiveRpid(props.focusRpid))
const parsedFocusRootRpid = computed(() => parsePositiveRpid(props.focusRootRpid))
const targetFocusRoot = computed(() => parsedFocusRootRpid.value ?? parsedFocusRpid.value)
const targetFocusRpid = computed(() => parsedFocusRpid.value ?? parsedFocusRootRpid.value)
const focusSignature = computed(() =>
  cacheKey.value && targetFocusRoot.value && targetFocusRpid.value
    ? `${cacheKey.value}|${targetFocusRoot.value}|${targetFocusRpid.value}`
    : '',
)
const isFocusingTarget = computed(
  () =>
    focusingTarget.value ||
    activeHighlightRpid.value !== null ||
    locatedState.value === 'loading' ||
    (Boolean(focusSignature.value) &&
      resolvedFocusSignature.value !== focusSignature.value &&
      dismissedFocusSignature.value !== focusSignature.value),
)
const normalizedReplyType = computed(() => {
  const raw = props.replyType
  return typeof raw === 'number' && Number.isFinite(raw) && raw > 0 ? Math.floor(raw) : 1
})
const cacheKey = computed(() =>
  buildCommentCacheKey(props.videoId ?? '', normalizedOid.value, normalizedReplyType.value),
)
const commentsState = computed(() => commentsStore.byVideo[cacheKey.value] ?? null)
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

function buildTargetParams(): CommentTargetInput {
  if (normalizedOid.value) {
    return {
      oidStr: normalizedOid.value,
      replyType: normalizedReplyType.value,
    }
  }
  return {
    videoId: props.videoId ?? '',
    aid: resolvedAid.value,
  }
}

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

function sanitizeRepliesPreview(item: CommentModel): CommentModel {
  if (!item.repliesPreview.length) return item
  const visible = item.repliesPreview.filter((reply) => !blocklistStore.isCommentBlocked(reply))
  if (visible.length === item.repliesPreview.length) return item
  return { ...item, repliesPreview: visible }
}

function getFilteredSubReplies(rootRpid: number) {
  const state = commentsState.value?.replies[rootRpid] ?? null
  if (!state || !state.items.length) return state
  const visible = state.items.filter((reply) => !blocklistStore.isCommentBlocked(reply))
  if (visible.length === state.items.length) return state
  return { ...state, items: visible }
}

const locatedDisplayRoot = computed<CommentModel | null>(() => {
  const root = locatedRoot.value
  if (!root || blocklistStore.isCommentBlocked(root)) return null
  return sanitizeRepliesPreview(root)
})

const locatedFilteredReplies = computed<SubRepliesState | null>(() => {
  const state = locatedReplies.value
  if (!state) return null
  if (!state.items.length) return state
  const visible = state.items.filter((reply) => !blocklistStore.isCommentBlocked(reply))
  if (visible.length === state.items.length) return state
  return { ...state, items: visible }
})

const filteredComments = computed<CommentModel[]>(() => {
  const pinnedLocatedRpid = locatedState.value === 'ready' ? (locatedRoot.value?.rpid ?? null) : null
  return displayComments.value
    .filter((item) => item.rpid !== pinnedLocatedRpid && !blocklistStore.isCommentBlocked(item))
    .map(sanitizeRepliesPreview)
})

const hasComments = computed(() => displayComments.value.length > 0)
const isInitialLoading = computed(() => Boolean(props.deferLoad) || (status.value === 'loading' && !hasComments.value))
const isInitialError = computed(() => status.value === 'error' && !hasComments.value)
const isTerminalState = computed(
  () =>
    isInitialError.value
    && (terminalError.value || isTerminalCommentError(commentsState.value?.error ?? '')),
)
const displayInitialError = computed(() =>
  humanizeAppError(commentsState.value?.error ?? '', '评论加载失败，请稍后重试。'),
)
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
  emit('navigateAway')
  void router?.push('/login')
}

function openUserSpace(mid: string) {
  if (!mid) return
  emit('navigateAway')
  void router?.push(`/space/${encodeURIComponent(mid)}`)
}

function openVideoRef(targetVideoId: string) {
  const id = targetVideoId.trim()
  const currentVideoId = (props.videoId ?? '').trim()
  if (!id || (currentVideoId && id.toLowerCase() === currentVideoId.toLowerCase())) return
  emit('navigateAway')
  emit('openVideo', id)
  void router?.push(`/video/${encodeURIComponent(id)}`)
}

let emojiPointerActive = false

function onEmojiPointerDown() {
  emojiPointerActive = true
}

function onEmojiPointerCancel() {
  emojiPointerActive = false
}

function onEmojiAreaClick() {
  emojiPointerActive = false
  composerFocused.value = true
  void nextTick(() => {
    const form = composerFormRef.value
    if (form && typeof document !== 'undefined' && !form.contains(document.activeElement)) {
      composerRef.value?.focus({ preventScroll: true })
    }
    emojiPopoverRef.value?.reposition()
  })
}

function handleComposerFocusIn(event: FocusEvent) {
  const target = event.target as HTMLElement | null
  if (emojiPointerActive && target?.closest('.emoji-popover')) return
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
  const key = cacheKey.value
  if (!key || !showComments.value || props.commentsDisabled || props.deferLoad) return
  const state = commentsStore.ensure(key)
  if (append && (loadingMore.value || state.isEnd)) return

  const intent = ++listIntent
  if (append) {
    loadingMore.value = true
    loadMoreError.value = ''
  } else {
    loadingMore.value = false
    loadMoreError.value = ''
    terminalError.value = false
    expandedRoots.value = {}
    replyTarget.value = null
    replyDraft.value = ''
    replyError.value = ''
    commentsStore.begin(key, sort, false)
  }

  try {
    const page = await services.comments.list({
      ...buildTargetParams(),
      sort,
      next: append ? state.next : undefined,
      offset: append ? (state.nextOffset ?? undefined) : undefined,
    })
    if (disposed || intent !== listIntent || key !== cacheKey.value) return
    terminalError.value = false
    commentsStore.complete(key, page, append)
  } catch (caught) {
    if (disposed || intent !== listIntent || key !== cacheKey.value) return
    const terminal = !append && isTerminalCommentError(caught)
    const msg = humanizeAppError(caught, '评论加载失败，请稍后重试。')
    if (append) {
      loadMoreError.value = msg
    } else {
      terminalError.value = terminal
      commentsStore.fail(key, msg)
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
  if (props.commentsDisabled) return
  const message = draft.value.trim()
  if (!message || posting.value) return
  if (!isAuthenticated.value) {
    actionNotice.value = '登录后即可发表评论、点赞和回复'
    actionNoticeNeedsLogin.value = true
    return
  }

  const key = cacheKey.value
  if (!key) return
  posting.value = true
  postError.value = ''
  actionNotice.value = ''
  actionNoticeNeedsLogin.value = false
  try {
    const created = await services.comments.post({
      ...buildTargetParams(),
      message,
    })
    if (disposed || key !== cacheKey.value) return
    commentsStore.prependPosted(key, created)
    emit('commentCountDelta', 1)
    draft.value = ''
    if (composerRef.value) composerRef.value.style.height = ''
  } catch (caught) {
    if (disposed || key !== cacheKey.value) return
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

function clearFocusVerifyTimers() {
  if (focusVerifyRafId !== null && typeof cancelAnimationFrame === 'function') {
    cancelAnimationFrame(focusVerifyRafId)
    focusVerifyRafId = null
  }
  if (focusVerifyTimer !== null) {
    clearTimeout(focusVerifyTimer)
    focusVerifyTimer = null
  }
}

function clearHighlightTimer() {
  clearFocusVerifyTimers()
  if (focusHighlightTimer !== null) {
    clearTimeout(focusHighlightTimer)
    focusHighlightTimer = null
  }
  activeHighlightRpid.value = null
  focusingTarget.value = false
}

function resetLocatedState() {
  focusRequestVersion++
  clearHighlightTimer()
  locatedState.value = 'idle'
  locatedRoot.value = null
  locatedReplies.value = null
  locatedExpanded.value = true
  resolvedFocusSignature.value = ''
}

function findScrollContainer(el: HTMLElement | null): HTMLElement | null {
  return findClosestScrollSurface(el, 'y')
}

function getVisibleVerticalBounds(container: HTMLElement | null): { top: number; bottom: number } {
  const vh = typeof window !== 'undefined' ? window.innerHeight : 0
  let top = 0
  let bottom = vh
  let cRect: DOMRect | null = null
  if (container) {
    cRect = container.getBoundingClientRect()
    top = Math.max(0, cRect.top)
    bottom = vh > 0 ? Math.min(vh, cRect.bottom) : cRect.bottom
  }
  const insideDrawer = Boolean(container?.closest('.modal-body, dialog.ui-drawer'))
  if (!insideDrawer && typeof document !== 'undefined') {
    const sticky = document.querySelector<HTMLElement>('.detail-page .media-sticky-shell, .detail-page .media-entry')
    if (sticky) {
      const sRect = sticky.getBoundingClientRect()
      const overlapsHorizontally =
        !cRect || (sRect.width > 0 && sRect.right > cRect.left && sRect.left < cRect.right)
      const stickyStyle =
        typeof window !== 'undefined' && typeof window.getComputedStyle === 'function'
          ? window.getComputedStyle(sticky)
          : null
      if (sRect.height > 0 && overlapsHorizontally && stickyStyle?.position === 'sticky') {
        const stickyTopOffset = Math.max(0, Number.parseFloat(stickyStyle.top) || 0)
        const effectiveBottom =
          sRect.top <= top + 16
            ? sRect.bottom + 8
            : top + stickyTopOffset + sRect.height + 8
        if (effectiveBottom > top && effectiveBottom < bottom - 80) {
          top = effectiveBottom
        }
      }
    }
  }
  return { top, bottom }
}

function isElementVisibleInBounds(el: HTMLElement, bounds: { top: number; bottom: number }): boolean {
  if (typeof el.getBoundingClientRect !== 'function') return false
  const rect = el.getBoundingClientRect()
  if (rect.height === 0 && rect.width === 0) return false
  if (bounds.bottom <= bounds.top) return false
  const available = bounds.bottom - bounds.top - 8
  if (available > 0 && rect.height >= available) {
    return rect.top >= bounds.top && rect.top <= bounds.top + Math.max(48, available * 0.35)
  }
  return rect.top >= bounds.top + 4 && rect.bottom <= bounds.bottom - 4
}

function scrollElementForFocus(
  el: HTMLElement,
  container?: HTMLElement | null,
  bounds?: { top: number; bottom: number },
  preferredBlock: 'center' | 'start' = 'center',
) {
  const targetContainer = container ?? findScrollContainer(el)
  if (targetContainer) {
    const cRect =
      typeof targetContainer.getBoundingClientRect === 'function'
        ? targetContainer.getBoundingClientRect()
        : null
    const elRect = typeof el.getBoundingClientRect === 'function' ? el.getBoundingClientRect() : null
    const extraTop =
      bounds && cRect ? Math.max(0, bounds.top - Math.max(0, cRect.top)) : 0
    const extraBottom =
      bounds && cRect ? Math.max(0, cRect.bottom - bounds.bottom) : 0
    const visibleHeight = bounds ? Math.max(0, bounds.bottom - bounds.top - 16) : 0
    const block: 'center' | 'start' =
      preferredBlock === 'start' ||
      (elRect && visibleHeight > 0 && elRect.height >= visibleHeight) ||
      extraTop > 0
        ? 'start'
        : 'center'
    scrollElementWithinContainer(el, targetContainer, {
      block,
      paddingTop: extraTop + 12,
      paddingBottom: extraBottom + 12,
      behavior: 'auto',
    })
    return
  }
  scrollElementIntoClosestSurface(el, {
    block: preferredBlock,
    paddingTop: 12,
    paddingBottom: 12,
    behavior: 'auto',
  })
}

function alignFocusedComment(rpid: number, mode: 'inline' | 'located'): boolean {
  if (disposed || !active) return true
  const targetEl = sectionRef.value?.querySelector<HTMLElement>(`[data-comment-rpid="${rpid}"]`)
  const cardEl =
    mode === 'located'
      ? sectionRef.value?.querySelector<HTMLElement>('[data-testid="located-comment-card"]')
      : null

  if (mode === 'located' && cardEl) {
    const container = findScrollContainer(cardEl)
    const bounds = getVisibleVerticalBounds(container)
    const headEl = cardEl.querySelector<HTMLElement>('.located-comment-head') ?? cardEl
    const headVisible = isElementVisibleInBounds(headEl, bounds)
    const targetVisible = targetEl ? isElementVisibleInBounds(targetEl, bounds) : headVisible
    if (headVisible && targetVisible) return true

    if (
      targetEl &&
      typeof cardEl.getBoundingClientRect === 'function' &&
      typeof targetEl.getBoundingClientRect === 'function'
    ) {
      const cardRect = cardEl.getBoundingClientRect()
      const targetRect = targetEl.getBoundingClientRect()
      const visibleHeight = bounds.bottom - bounds.top
      const span = targetRect.bottom - cardRect.top
      if (visibleHeight <= 0 || span <= Math.max(0, visibleHeight - 16)) {
        scrollElementForFocus(cardEl, container, bounds, 'start')
        return false
      }
    }
    scrollElementForFocus(targetEl ?? cardEl, container, bounds, 'center')
    return false
  }

  if (!targetEl) return false
  const container = findScrollContainer(targetEl)
  const bounds = getVisibleVerticalBounds(container)
  if (isElementVisibleInBounds(targetEl, bounds)) return true
  scrollElementForFocus(targetEl, container, bounds, 'center')
  return false
}

function triggerHighlightAndScroll(rpid: number, mode: 'inline' | 'located' = 'inline') {
  clearHighlightTimer()
  focusingTarget.value = true
  activeHighlightRpid.value = rpid
  void nextTick(() => {
    if (disposed || !active || activeHighlightRpid.value !== rpid) return
    // Pass 1: .comment-list.is-focusing-target disables content-visibility: auto so all
    // preceding comment items materialize true layout heights before measuring target offset.
    alignFocusedComment(rpid, mode)

    // Pass 2 & 3: layout-settled verification after next paint / async sub-layout settlement
    const schedulePostPaintVerify = () => {
      focusVerifyTimer = setTimeout(() => {
        focusVerifyTimer = null
        if (disposed || !active || activeHighlightRpid.value !== rpid) return
        alignFocusedComment(rpid, mode)
      }, 120)
    }

    if (typeof requestAnimationFrame === 'function') {
      focusVerifyRafId = requestAnimationFrame(() => {
        focusVerifyRafId = null
        if (disposed || !active || activeHighlightRpid.value !== rpid) return
        alignFocusedComment(rpid, mode)
        schedulePostPaintVerify()
      })
    } else {
      schedulePostPaintVerify()
    }
  })
  focusHighlightTimer = setTimeout(() => {
    clearFocusVerifyTimers()
    activeHighlightRpid.value = null
    focusingTarget.value = false
    focusHighlightTimer = null
  }, 2_400)
}

function isCommentNotFoundError(caught: unknown): boolean {
  return caught instanceof AppError && (caught.code === 'COMMENT_NOT_FOUND' || caught.code === 'NOT_FOUND')
}

function patchCommentLike(item: CommentModel, rpid: number, liked: boolean): CommentModel {
  let changed = false
  let nextLiked = item.liked
  let nextCount = item.likeCount
  if (item.rpid === rpid && item.liked !== liked) {
    nextLiked = liked
    nextCount = Math.max(0, item.likeCount + (liked ? 1 : -1))
    changed = true
  }
  let nextPreview = item.repliesPreview
  if (item.repliesPreview.length) {
    const mapped = item.repliesPreview.map((sub) => patchCommentLike(sub, rpid, liked))
    if (mapped.some((sub, idx) => sub !== item.repliesPreview[idx])) {
      nextPreview = mapped
      changed = true
    }
  }
  if (!changed) return item
  return { ...item, liked: nextLiked, likeCount: nextCount, repliesPreview: nextPreview }
}

function patchLocatedLike(rpid: number, liked: boolean) {
  if (locatedRoot.value) {
    const nextRoot = patchCommentLike(locatedRoot.value, rpid, liked)
    if (nextRoot !== locatedRoot.value) locatedRoot.value = nextRoot
  }
  if (locatedReplies.value && locatedReplies.value.items.length) {
    const mapped = locatedReplies.value.items.map((sub) => patchCommentLike(sub, rpid, liked))
    if (mapped.some((sub, idx) => sub !== locatedReplies.value!.items[idx])) {
      locatedReplies.value = { ...locatedReplies.value, items: mapped }
    }
  }
}

function dismissLocated() {
  if (focusSignature.value) {
    dismissedFocusSignature.value = focusSignature.value
  }
  resetLocatedState()
  emit('dismissFocus')
  emit('clearFocus')
}

async function resolveFocusedComment() {
  if (!showComments.value || props.commentsDisabled || props.deferLoad || !cacheKey.value) return
  const sig = focusSignature.value
  const rootId = targetFocusRoot.value
  const rpid = targetFocusRpid.value
  if (!sig || !rootId || !rpid) {
    if (locatedState.value !== 'idle' || activeHighlightRpid.value !== null) {
      resetLocatedState()
    }
    return
  }
  if (sig === dismissedFocusSignature.value || sig === resolvedFocusSignature.value) return
  if (status.value !== 'ready' && status.value !== 'empty') return

  // Path A: first-page hit (root comment or preview sub-reply)
  let matchedRoot = displayComments.value.find((item) => item.rpid === rootId) ?? null
  if (!matchedRoot && parsedFocusRootRpid.value === null) {
    matchedRoot =
      displayComments.value.find((item) => item.repliesPreview.some((sub) => sub.rpid === rpid)) ?? null
  }
  if (matchedRoot && !blocklistStore.isCommentBlocked(matchedRoot)) {
    const version = ++focusRequestVersion
    const key = cacheKey.value
    locatedState.value = 'idle'
    locatedRoot.value = null
    locatedReplies.value = null
    resolvedFocusSignature.value = sig

    if (rpid !== matchedRoot.rpid) {
      expandedRoots.value = { ...expandedRoots.value, [matchedRoot.rpid]: true }
      const existingSub = commentsState.value?.replies[matchedRoot.rpid]
      const alreadyLoaded = Boolean(existingSub && existingSub.items.some((sub) => sub.rpid === rpid))
      if (!alreadyLoaded) {
        await loadRepliesPage(matchedRoot.rpid, 1, false)
        if (disposed || version !== focusRequestVersion || key !== cacheKey.value || sig !== focusSignature.value) {
          return
        }
      }
    }
    triggerHighlightAndScroll(rpid, 'inline')
    return
  }

  // Path B: direct server lookup via /x/v2/reply/reply (ZERO fake pagination scan)
  const version = ++focusRequestVersion
  const key = cacheKey.value
  locatedState.value = 'loading'
  locatedRoot.value = null
  locatedReplies.value = null
  locatedExpanded.value = true

  try {
    const result = await services.comments.replies({
      ...buildTargetParams(),
      root: rootId,
      page: 1,
      pageSize: 20,
    })
    if (disposed || version !== focusRequestVersion || key !== cacheKey.value || sig !== focusSignature.value) {
      return
    }
    if (!result.root) {
      locatedState.value = 'missing'
      locatedRoot.value = null
      locatedReplies.value = null
      resolvedFocusSignature.value = sig
      return
    }
    locatedRoot.value = result.root
    locatedReplies.value = {
      items: result.items,
      page: result.page,
      total: Math.max(result.total, result.root.replyCount, result.items.length),
      hasMore: result.hasMore,
      loading: false,
      error: null,
    }
    locatedExpanded.value = true
    locatedState.value = 'ready'
    resolvedFocusSignature.value = sig
    triggerHighlightAndScroll(rpid, 'located')
  } catch (caught) {
    if (disposed || version !== focusRequestVersion || key !== cacheKey.value || sig !== focusSignature.value) {
      return
    }
    if (isCommentNotFoundError(caught)) {
      locatedState.value = 'missing'
      locatedRoot.value = null
      locatedReplies.value = null
      resolvedFocusSignature.value = sig
    } else {
      locatedState.value = 'idle'
      locatedRoot.value = null
      locatedReplies.value = null
      resolvedFocusSignature.value = sig
      actionNotice.value = '定位评论加载失败，可浏览下方评论列表'
      actionNoticeNeedsLogin.value = false
    }
  }
}

async function handleLocatedLoadMoreReplies() {
  const root = locatedRoot.value
  const sub = locatedReplies.value
  if (!root || !sub || sub.loading || !sub.hasMore) return
  const key = cacheKey.value
  const version = focusRequestVersion
  locatedReplies.value = { ...sub, loading: true, error: null }
  try {
    const result = await services.comments.replies({
      ...buildTargetParams(),
      root: root.rpid,
      page: sub.page + 1,
      pageSize: 20,
    })
    if (disposed || version !== focusRequestVersion || key !== cacheKey.value || locatedRoot.value?.rpid !== root.rpid) {
      return
    }
    const seen = new Set(sub.items.map((item) => item.rpid))
    const merged = [...sub.items, ...result.items.filter((item) => !seen.has(item.rpid))]
    locatedReplies.value = {
      items: merged,
      page: result.page,
      total: Math.max(result.total, sub.total, merged.length),
      hasMore: result.hasMore,
      loading: false,
      error: null,
    }
  } catch {
    if (disposed || version !== focusRequestVersion || key !== cacheKey.value || !locatedReplies.value) return
    locatedReplies.value = { ...locatedReplies.value, loading: false, error: '加载回复失败，请重试。' }
  }
}

function handleLocatedExpandReplies() {
  locatedExpanded.value = true
}

function handleLocatedCollapseReplies() {
  locatedExpanded.value = false
}

async function handleLike(comment: CommentModel) {
  if (props.commentsDisabled) return
  if (!isAuthenticated.value) {
    actionNotice.value = '登录后即可发表评论、点赞和回复'
    actionNoticeNeedsLogin.value = true
    return
  }
  if (likingRpids.value.has(comment.rpid)) return

  const key = cacheKey.value
  if (!key) return
  const nextLiked = !comment.liked
  actionNotice.value = ''
  actionNoticeNeedsLogin.value = false
  likingRpids.value = new Set(likingRpids.value).add(comment.rpid)
  commentsStore.toggleLikeOptimistic(key, comment.rpid, nextLiked)
  patchLocatedLike(comment.rpid, nextLiked)

  try {
    await services.comments.like({
      ...buildTargetParams(),
      rpid: comment.rpid,
      liked: nextLiked,
    })
  } catch (caught) {
    commentsStore.toggleLikeOptimistic(key, comment.rpid, !nextLiked)
    patchLocatedLike(comment.rpid, !nextLiked)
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
  if (props.commentsDisabled) return
  if (!isAuthenticated.value || !currentUserId.value) {
    actionNotice.value = '登录后即可发表评论、点赞和回复'
    actionNoticeNeedsLogin.value = true
    return
  }
  if (String(comment.memberMid) !== String(currentUserId.value)) return
  if (deletingRpids.value.has(comment.rpid)) return

  const key = cacheKey.value
  if (!key) return
  actionNotice.value = ''
  actionNoticeNeedsLogin.value = false
  deletingRpids.value = new Set(deletingRpids.value).add(comment.rpid)
  const snapshot = commentsStore.removeComment(key, comment.rpid)
  const locatedSnapshot =
    locatedRoot.value &&
    (locatedRoot.value.rpid === comment.rpid ||
      Boolean(locatedReplies.value?.items.some((item) => item.rpid === comment.rpid)))
      ? {
          state: locatedState.value,
          root: locatedRoot.value,
          replies: locatedReplies.value ? { ...locatedReplies.value, items: [...locatedReplies.value.items] } : null,
        }
      : null
  if (locatedSnapshot) {
    if (locatedRoot.value?.rpid === comment.rpid) {
      locatedState.value = 'idle'
      locatedRoot.value = null
      locatedReplies.value = null
    } else if (locatedReplies.value) {
      const remaining = locatedReplies.value.items.filter((item) => item.rpid !== comment.rpid)
      locatedReplies.value = {
        ...locatedReplies.value,
        items: remaining,
        total: Math.max(remaining.length, locatedReplies.value.total - 1),
      }
      if (locatedRoot.value) {
        locatedRoot.value = {
          ...locatedRoot.value,
          replyCount: Math.max(0, locatedRoot.value.replyCount - 1),
          repliesPreview: locatedRoot.value.repliesPreview.filter((item) => item.rpid !== comment.rpid),
        }
      }
    }
  }
  if (replyTarget.value?.parent === comment.rpid || replyTarget.value?.root === comment.rpid) {
    replyTarget.value = null
    replyDraft.value = ''
    replyError.value = ''
  }

  try {
    await services.comments.delete({
      ...buildTargetParams(),
      rpid: comment.rpid,
    })
    emit('commentCountDelta', -1)
  } catch (caught) {
    if (snapshot) {
      commentsStore.restoreComment(key, snapshot)
    }
    if (locatedSnapshot) {
      locatedState.value = locatedSnapshot.state
      locatedRoot.value = locatedSnapshot.root
      locatedReplies.value = locatedSnapshot.replies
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
  if (props.commentsDisabled) return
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
  const key = cacheKey.value
  if (!key) return
  replyPosting.value = true
  replyError.value = ''
  try {
    const created = await services.comments.post({
      ...buildTargetParams(),
      message,
      root: target.root,
      parent: target.parent,
    })
    if (disposed || key !== cacheKey.value) return
    const rootComment = displayComments.value.find((item) => item.rpid === target.root)
    const needsExpand = Boolean(
      rootComment &&
        rootComment.repliesPreview.length >= 3 &&
        !expandedRoots.value[target.root],
    )
    commentsStore.prependPosted(key, created)
    if (locatedRoot.value && target.root === locatedRoot.value.rpid) {
      locatedRoot.value = {
        ...locatedRoot.value,
        replyCount: locatedRoot.value.replyCount + 1,
      }
      const prevSub = locatedReplies.value
      const nextItems = prevSub
        ? [created, ...prevSub.items.filter((item) => item.rpid !== created.rpid)]
        : [created]
      locatedReplies.value = {
        items: nextItems,
        page: prevSub?.page ?? 1,
        total: Math.max((prevSub?.total ?? 0) + 1, nextItems.length),
        hasMore: prevSub?.hasMore ?? false,
        loading: false,
        error: null,
      }
      locatedExpanded.value = true
    }
    emit('commentCountDelta', 1)
    if (needsExpand) {
      handleExpandReplies(target.root)
    }
    replyTarget.value = null
    replyDraft.value = ''
  } catch (caught) {
    if (disposed || key !== cacheKey.value) return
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
  const key = cacheKey.value
  if (!key) return
  commentsStore.beginReplies(key, rootRpid)
  try {
    const result = await services.comments.replies({
      ...buildTargetParams(),
      root: rootRpid,
      page,
      pageSize: 10,
    })
    if (disposed || key !== cacheKey.value) return
    commentsStore.completeReplies(key, rootRpid, result, append)
  } catch {
    if (disposed || key !== cacheKey.value) return
    commentsStore.failReplies(key, rootRpid, '加载回复失败，请重试。')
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
  [cacheKey, showComments, () => Boolean(props.commentsDisabled), () => Boolean(props.deferLoad)] as const,
  ([key, enabled, disabled, deferred], prev) => {
    const targetChanged = !prev || prev[0] !== key
    if (targetChanged) {
      draft.value = ''
      composerFocused.value = false
      postError.value = ''
      actionNotice.value = ''
      actionNoticeNeedsLogin.value = false
      replyTarget.value = null
      replyDraft.value = ''
      replyError.value = ''
      terminalError.value = false
      expandedRoots.value = {}
      dismissedFocusSignature.value = ''
      resetLocatedState()
      closeLightbox(false)
    }
    if (!key || !enabled || disabled || deferred) {
      disconnectObserver()
      if (commentsStore.activeVideoId === key) {
        commentsStore.setActiveVideo(null)
      }
      return
    }
    if (active) {
      commentsStore.setActiveVideo(key)
    }
    const existing = commentsStore.byVideo[key]
    if (!existing || existing.status === 'idle' || existing.status === 'error') {
      void loadComments(existing?.sort ?? 'hot', false)
    }
  },
  { immediate: true },
)

watch(
  [focusSignature, status, showComments, () => Boolean(props.commentsDisabled), () => Boolean(props.deferLoad)] as const,
  ([sig], prev) => {
    const prevSig = prev?.[0] ?? ''
    if (sig !== prevSig) {
      if (!sig) {
        dismissedFocusSignature.value = ''
        resetLocatedState()
        return
      }
      if (sig !== dismissedFocusSignature.value) {
        resetLocatedState()
      }
    }
    void resolveFocusedComment()
  },
  { immediate: true },
)

onActivated(() => {
  active = true
  if (cacheKey.value && showComments.value) {
    commentsStore.setActiveVideo(cacheKey.value)
  }
  setupObserver()
})

function openLightbox(payload: CommentImagePreviewRequest) {
  const images = payload.images.filter((url) => typeof url === 'string' && url.trim().length > 0)
  if (!images.length) return
  lightboxReturnFocusEl.value =
    payload.triggerEl ??
    (typeof document !== 'undefined' ? (document.activeElement as HTMLElement | null) : null)
  lightboxImages.value = images
  lightboxIndex.value = Math.max(0, Math.min(payload.index, images.length - 1))
  lightboxOpen.value = true
}

function closeLightbox(_restoreFocus = false) {
  lightboxOpen.value = false
}

onDeactivated(() => {
  active = false
  clearHighlightTimer()
  closeLightbox(false)
  disconnectObserver()
  if (commentsStore.activeVideoId === cacheKey.value) {
    commentsStore.setActiveVideo(null)
  }
})

defineExpose({
  setSort: handleSortChange,
})

onBeforeUnmount(() => {
  emojiPointerActive = false
  disposed = true
  active = false
  listIntent++
  focusRequestVersion++
  clearHighlightTimer()
  closeLightbox(false)
  disconnectObserver()
  if (commentsStore.activeVideoId === cacheKey.value) {
    commentsStore.setActiveVideo(null)
  }
})
</script>

<template>
  <section
    v-if="showComments"
    ref="sectionRef"
    class="comment-section"
    :class="{ 'is-tab-embedded': hideHeading }"
    aria-label="评论区"
  >
    <header
      v-if="!hideHeading || (!hideSort && !commentsDisabled && !isTerminalState)"
      class="section-header"
      :class="{ 'is-compact': hideHeading }"
    >
      <h2 v-if="!hideHeading">评论 <span v-if="!commentsDisabled && !isTerminalState" class="count">{{ totalCountLabel }}</span></h2>
      <div v-if="!hideSort && !commentsDisabled && !isTerminalState" class="header-controls">
        <div class="sort-tabs" role="tablist" aria-label="评论排序">
          <template v-for="(option, idx) in SORT_OPTIONS" :key="option.value">
            <span v-if="idx > 0" class="sort-sep" aria-hidden="true">/</span>
            <button
              type="button"
              role="tab"
              class="sort-tab"
              :class="{ 'is-active': currentSort === option.value }"
              :aria-selected="currentSort === option.value"
              @click="handleSortChange(option.value)"
            >
              {{ option.label }}
            </button>
          </template>
        </div>
      </div>
    </header>

    <UiEmptyState v-if="commentsDisabled" data-testid="comments-unavailable">
      该剧集暂未开放评论
    </UiEmptyState>

    <template v-else>
    <template v-if="!isTerminalState">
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
        data-scroll-surface="y"
        rows="1"
        placeholder="发一条友善的评论..."
        aria-label="发表评论"
        :disabled="posting"
        @input="autoResizeComposer"
        @keydown.ctrl.enter.prevent="submitComment"
        @keydown.meta.enter.prevent="submitComment"
      />
      <div class="composer-bar">
        <span
          class="emoji-popover-wrap"
          @pointerdown.capture="onEmojiPointerDown"
          @pointerup.capture="onEmojiPointerCancel"
          @pointercancel="onEmojiPointerCancel"
          @mousedown.prevent
          @click="onEmojiAreaClick"
        >
        <UiPopover ref="emojiPopoverRef" label="选择表情" align="left" :collision-anchor="composerFormRef" class="emoji-popover">
          <template #trigger><Smile /></template>
          <BiliEmotePicker
            @select="insertEmoji"
            @layout-change="emojiPopoverRef?.reposition()"
          />
        </UiPopover>
        </span>
        <UiButton
          type="submit"
          class="primary submit-btn"
          :class="{ 'is-compact-send': !isComposerExpanded }"
          aria-label="发送评论"
          :loading="posting"
          :disabled="!hasDraftContent || posting"
        >
          <SendHorizontal v-if="!isComposerExpanded" aria-hidden="true" />
          <span v-else>发送</span>
        </UiButton>
      </div>
      <UiInlineMessage v-if="postError" error>{{ postError }}</UiInlineMessage>
    </form>

    <div v-else class="login-prompt">
      <span>登录后即可发表评论、点赞和回复</span>
      <UiButton class="text-button login-cta" @click="goToLogin">去登录</UiButton>
    </div>
    </template>

    <div v-if="actionNotice" class="action-notice" role="status">
      <span>{{ actionNotice }}</span>
      <UiButton v-if="actionNoticeNeedsLogin" class="text-button notice-login-btn" @click="goToLogin">
        去登录
      </UiButton>
    </div>


    <div
      v-if="locatedState === 'loading'"
      class="located-comment-card"
      aria-busy="true"
      data-testid="located-comment-loading"
    >
      <div class="located-comment-head">
        <span class="located-comment-label">
          <CornerDownRight class="located-icon" aria-hidden="true" />
          <span class="located-title">定位评论</span>
          <span class="located-sub">· 正在定位</span>
        </span>
        <UiIconButton
          class="located-close-btn"
          aria-label="收起定位"
          title="收起定位"
          data-testid="located-comment-dismiss"
          @click="dismissLocated"
        >
          <X />
        </UiIconButton>
      </div>
      <div class="located-comment-body located-skeleton-body">
        <UiSkeleton width="2rem" height="2rem" class="skeleton-avatar" label="正在定位评论" />
        <div class="skeleton-body">
          <UiSkeleton :lines="2" label="正在加载定位评论" />
        </div>
      </div>
    </div>

    <div
      v-else-if="locatedState === 'ready' && locatedDisplayRoot"
      class="located-comment-card"
      data-testid="located-comment-card"
    >
      <div class="located-comment-head">
        <span class="located-comment-label">
          <CornerDownRight class="located-icon" aria-hidden="true" />
          <span class="located-title">定位评论</span>
          <span class="located-sub">· 来自消息通知</span>
        </span>
        <UiIconButton
          class="located-close-btn"
          aria-label="收起定位"
          title="收起定位"
          data-testid="located-comment-dismiss"
          @click="dismissLocated"
        >
          <X />
        </UiIconButton>
      </div>
      <div class="located-comment-body">
        <CommentItem
          :comment="locatedDisplayRoot"
          :sub-replies="locatedFilteredReplies"
          :expanded="locatedExpanded"
          :active-reply-parent="replyTarget?.parent ?? null"
          :reply-draft="replyDraft"
          :reply-posting="replyPosting"
          :reply-error="replyError"
          :liking-rpids="likingRpids"
          :deleting-rpids="deletingRpids"
          :current-user-id="currentUserId"
          :show-badges="showCommentBadges"
          :focused-rpid="activeHighlightRpid"
          @seek="emit('seek', $event)"
          @like="handleLike"
          @delete="handleDelete"
          @reply="handleOpenReply"
          @cancel-reply="cancelReply"
          @update:reply-draft="replyDraft = $event"
          @submit-reply="submitReply"
          @expand-replies="handleLocatedExpandReplies"
          @load-more-replies="handleLocatedLoadMoreReplies"
          @collapse-replies="handleLocatedCollapseReplies"
          @open-user="openUserSpace"
          @open-video="openVideoRef"
          @preview-image="openLightbox($event)"
        />
      </div>
    </div>

    <div
      v-else-if="locatedState === 'missing'"
      class="located-comment-missing"
      role="status"
      data-testid="located-comment-missing"
    >
      <span class="located-missing-copy">
        <Info class="located-missing-icon" aria-hidden="true" />
        <span>原评论可能已被删除或折叠</span>
      </span>
      <UiIconButton
        class="located-close-btn"
        aria-label="关闭提示"
        title="关闭提示"
        data-testid="located-missing-dismiss"
        @click="dismissLocated"
      >
        <X />
      </UiIconButton>
    </div>

    <div v-if="isInitialLoading" class="skeleton-list" aria-busy="true">
      <div v-for="i in 4" :key="i" class="skeleton-row">
        <UiSkeleton width="2.25rem" height="2.25rem" class="skeleton-avatar" label="正在加载评论" />
        <div class="skeleton-body">
          <UiSkeleton :lines="3" label="正在加载评论内容" />
        </div>
      </div>
    </div>

    <div
      v-else-if="isTerminalState"
      class="comments-terminal-state"
      role="status"
      data-testid="comments-terminal-state"
    >
      <MessageSquareOff class="terminal-icon" aria-hidden="true" />
      <p class="terminal-message">{{ displayInitialError }}</p>
    </div>

    <div v-else-if="isInitialError" class="error-state" role="alert" data-testid="comments-error-state">
      <p>{{ displayInitialError }}</p>
      <UiButton @click="loadComments(currentSort, false)">
        <RotateCcw />
        <span>重试</span>
      </UiButton>
    </div>

    <UiEmptyState v-else-if="isEmpty">
      暂无评论，来抢个沙发吧
    </UiEmptyState>

    <div v-else class="comment-list" :class="{ 'is-focusing-target': isFocusingTarget }">
      <CommentItem
        v-for="item in filteredComments"
        :key="item.rpid"
        :comment="item"
        :sub-replies="getFilteredSubReplies(item.rpid)"
        :expanded="Boolean(expandedRoots[item.rpid])"
        :active-reply-parent="replyTarget?.parent ?? null"
        :reply-draft="replyDraft"
        :reply-posting="replyPosting"
        :reply-error="replyError"
        :liking-rpids="likingRpids"
        :deleting-rpids="deletingRpids"
        :current-user-id="currentUserId"
        :show-badges="showCommentBadges"
        :focused-rpid="activeHighlightRpid"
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
    </template>

    <ImageGalleryLightbox
      :open="lightboxOpen"
      :images="lightboxImages"
      :initial-index="lightboxIndex"
      :return-focus-el="lightboxReturnFocusEl"
      aria-label="评论图片预览"
      image-alt="评论原图"
      test-id="comment-lightbox"
      @close="closeLightbox(false)"
    />
  </section>
</template>

<style scoped>
.comment-section {
  display: grid;
  grid-template-columns: minmax(0, 1fr);
  gap: .75rem;
  min-width: 0;
  margin-top: 1.25rem;
}

.located-comment-card {
  display: grid;
  grid-template-columns: minmax(0, 1fr);
  min-width: 0;
  margin-bottom: 0.35rem;
  scroll-margin-top: 0.75rem;
  background: var(--surface-1);
  border: 1px solid var(--border-strong);
  border-radius: var(--radius-md, 12px);
  box-shadow: var(--shadow-sm);
  overflow: clip;
}

.located-comment-head {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 0.5rem;
  min-width: 0;
  padding: 0.45rem 0.65rem 0.45rem 0.75rem;
  background: var(--surface-2);
  border-bottom: 1px solid var(--border-subtle);
}

.located-comment-label {
  display: inline-flex;
  align-items: center;
  gap: 0.35rem;
  min-width: 0;
  overflow: clip;
}

.located-icon {
  width: 0.875rem;
  height: 0.875rem;
  flex-shrink: 0;
  color: var(--accent-ink, var(--accent));
}

.located-title {
  flex-shrink: 0;
  font-size: var(--text-micro, 0.75rem);
  font-weight: 600;
  color: var(--ink);
  white-space: nowrap;
}

.located-sub {
  min-width: 0;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
  font-size: 0.72rem;
  color: var(--muted);
}

.located-close-btn {
  flex-shrink: 0;
  width: 1.75rem;
  height: 1.75rem;
  min-width: 1.75rem;
  min-height: 1.75rem;
  padding: 0;
  color: var(--muted);
}

.located-close-btn :deep(svg) {
  width: 0.9375rem;
  height: 0.9375rem;
}

.located-close-btn:hover {
  color: var(--ink);
}

.located-comment-body {
  padding: 0.25rem 0.85rem 0.5rem;
  min-width: 0;
}

.located-comment-body :deep(> .comment-item) {
  border-bottom: 0;
}

.located-skeleton-body {
  display: grid;
  grid-template-columns: 2rem minmax(0, 1fr);
  gap: 0.65rem;
  align-items: start;
  padding: 0.75rem 0.85rem;
}

.located-comment-missing {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 0.625rem;
  min-width: 0;
  padding: 0.5rem 0.65rem 0.5rem 0.75rem;
  margin-bottom: 0.25rem;
  border-radius: var(--radius-sm, 10px);
  border: 1px solid var(--border-subtle);
  background: var(--surface-2);
  color: var(--muted);
  font-size: var(--text-meta, 0.8125rem);
  line-height: 1.45;
}

.located-missing-copy {
  display: inline-flex;
  align-items: center;
  gap: 0.45rem;
  min-width: 0;
}

.located-missing-icon {
  width: 0.9375rem;
  height: 0.9375rem;
  flex-shrink: 0;
  color: var(--ink-tertiary, var(--muted));
}

@media (hover: none), (pointer: coarse) {
  .located-close-btn {
    width: 2.25rem;
    height: 2.25rem;
    min-width: 2.25rem;
    min-height: 2.25rem;
  }
}

.comment-section.is-tab-embedded {
  margin-top: 0;
}

.section-header {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  justify-content: space-between;
  gap: .5rem;
  padding-bottom: .35rem;
  border-bottom: 1px solid var(--border-subtle);
}

.section-header.is-compact {
  justify-content: flex-end;
  margin: -.2rem 0 -.25rem;
  padding: 0;
  border-bottom: 0;
}

.section-header h2 {
  display: inline-flex;
  align-items: baseline;
  gap: .4rem;
  margin: 0;
  font-size: var(--text-section, .9375rem);
  font-weight: 600;
  color: var(--ink);
}

.section-header .count {
  font-size: var(--text-meta, .8125rem);
  font-weight: 450;
  color: var(--muted);
  font-variant-numeric: tabular-nums;
}

.header-controls {
  display: flex;
  align-items: center;
  flex-shrink: 0;
}

.sort-tabs {
  display: inline-flex;
  align-items: center;
  gap: .2rem;
}

.sort-sep {
  font-size: .75rem;
  color: var(--ink-tertiary);
  user-select: none;
}

.sort-tab {
  position: relative;
  display: inline-flex;
  align-items: center;
  min-height: 2rem;
  padding: .25rem .35rem;
  border: 0;
  border-radius: var(--radius-xs, 6px);
  background: transparent;
  color: var(--muted);
  font-size: .78rem;
  font-weight: 450;
  white-space: nowrap;
  cursor: pointer;
  transition:
    color var(--motion-duration) var(--motion-easing),
    background var(--motion-duration) var(--motion-easing);
}

.sort-tab:hover {
  background: var(--surface-2);
  color: var(--ink);
}

.sort-tab:active:not(:disabled) {
  opacity: .76;
}

.sort-tab.is-active {
  color: var(--ink);
  font-weight: 600;
}

/* ── Rounded Pill Composer (v3.0 — Zero bare underline inputs) ─────── */
.composer {
  display: flex;
  align-items: center;
  gap: .35rem;
  min-height: 2.5rem;
  padding: .2rem .35rem .2rem .95rem;
  border: 1px solid var(--border-subtle);
  border-radius: var(--radius-pill, 999px);
  background: var(--surface-2);
  transition:
    border-color var(--motion-duration) var(--motion-easing),
    background var(--motion-duration) var(--motion-easing),
    border-radius var(--motion-duration) var(--motion-easing),
    padding var(--motion-duration) var(--motion-easing);
}

.composer:hover {
  border-color: var(--border-strong);
}

.composer:focus-within,
.composer.is-expanded {
  flex-direction: column;
  align-items: stretch;
  gap: .35rem;
  padding: .65rem .75rem .5rem .9rem;
  border-radius: 14px;
  border-color: var(--border-strong);
  background: var(--surface-2);
}

.composer-input {
  flex: 1 1 auto;
  align-self: center;
  width: 100%;
  min-width: 0;
  min-height: 2.25rem;
  padding: .45rem 0;
  border: 0;
  border-radius: 0;
  background: transparent;
  color: var(--ink);
  font: inherit;
  font-size: var(--text-body, .875rem);
  line-height: 1.4;
  resize: none;
  overflow-y: auto;
  overflow-x: clip;
}

.composer.is-expanded .composer-input {
  min-height: 3rem;
  padding: .1rem 0;
}

.composer-input::placeholder {
  color: var(--ink-tertiary);
}

.composer-input:focus {
  outline: none;
}

.composer-bar {
  display: inline-flex;
  align-items: center;
  justify-content: flex-end;
  gap: .25rem;
  flex-shrink: 0;
}

.composer.is-expanded .composer-bar {
  display: flex;
  justify-content: space-between;
  padding-top: .4rem;
  border-top: 1px solid var(--border-subtle);
}

.emoji-popover-wrap {
  display: inline-flex;
  align-items: center;
  flex-shrink: 0;
}

.emoji-popover :deep(.ui-popover-content) {
  padding: .25rem;
  overflow: clip;
  max-width: calc(100vw - 16px);
}

.emoji-popover :deep(button.ui-icon-button) {
  width: 2rem;
  min-width: 2rem;
  min-height: 2rem;
  padding: .3rem;
  border-radius: var(--radius-pill, 999px);
  color: var(--muted);
}

.emoji-popover :deep(button.ui-icon-button:hover) {
  background: var(--surface-hover);
  color: var(--ink);
}

.submit-btn {
  min-height: 2rem;
  padding: .25rem .9rem;
  border-radius: var(--radius-pill, 999px);
  font-size: var(--text-meta, .8125rem);
}

.submit-btn.is-compact-send {
  width: 2rem;
  min-width: 2rem;
  min-height: 2rem;
  padding: 0;
  background: transparent;
  color: var(--muted);
}

.submit-btn.is-compact-send:hover:not(:disabled) {
  background: var(--surface-hover);
  color: var(--ink);
}

.submit-btn.is-compact-send svg {
  width: .95rem;
  height: .95rem;
}

.login-prompt {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  justify-content: space-between;
  gap: .65rem;
  padding: .55rem .85rem;
  border: 1px solid var(--border-subtle);
  border-radius: var(--radius-md, 12px);
  background: var(--surface-2);
  color: var(--muted);
  font-size: var(--text-meta, .8125rem);
}

.login-cta {
  min-height: 2.125rem;
  padding: .3rem .8rem;
  color: var(--ink);
  font-weight: 550;
}

.action-notice {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  justify-content: space-between;
  gap: .6rem;
  padding: .5rem .8rem;
  border: 1px solid var(--border-subtle);
  border-radius: var(--radius-sm, 10px);
  background: var(--surface-2);
  color: var(--ink-secondary);
  font-size: var(--text-meta, .8125rem);
}

.notice-login-btn {
  min-height: 2.125rem;
  padding: .25rem .65rem;
  color: var(--ink);
  font-weight: 550;
  font-size: var(--text-meta, .8125rem);
}

.skeleton-list {
  display: grid;
}

.skeleton-row {
  display: grid;
  grid-template-columns: 2rem minmax(0, 1fr);
  gap: .65rem;
  padding: .85rem 0;
  border-bottom: 1px solid var(--border-subtle);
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
  font-size: var(--text-body, .875rem);
  text-align: center;
}

.comments-terminal-state {
  display: grid;
  justify-items: center;
  gap: .55rem;
  padding: 2rem 1.25rem;
  border-radius: var(--radius-md, 12px);
  background: var(--surface-2);
  border: 1px solid var(--border-subtle);
  text-align: center;
}

.terminal-icon {
  width: 1.375rem;
  height: 1.375rem;
  color: var(--ink-tertiary, var(--muted));
}

.terminal-message {
  margin: 0;
  font-size: var(--text-body, .875rem);
  color: var(--muted);
  line-height: 1.5;
}

.comment-list {
  display: grid;
  grid-template-columns: minmax(0, 1fr);
  min-width: 0;
  contain: style;
}

.comment-list > :deep(.comment-item) {
  content-visibility: auto;
  contain-intrinsic-size: auto 6.5rem;
  overflow-clip-margin: 6px;
}

.comment-list.is-focusing-target > :deep(.comment-item),
.comment-list > :deep(.comment-item.is-replying),
.comment-list > :deep(.comment-item:has(.reply-composer)),
.comment-list > :deep(.comment-item:has(.ui-popover-content)) {
  content-visibility: visible;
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
  padding-top: .75rem;
}

.load-more-btn {
  min-height: 2.375rem;
  padding: .35rem 1.1rem;
  color: var(--ink-secondary);
}

.list-end {
  padding-top: .85rem;
  color: var(--ink-tertiary);
  font-size: var(--text-micro, .75rem);
  text-align: center;
}

@media (max-width: 600px), (pointer: coarse) {
  .sort-tab,
  .login-cta,
  .notice-login-btn,
  .load-more-btn {
    min-height: 2.5rem;
  }

  .composer:not(.is-expanded) {
    min-height: 2.75rem;
  }

  .composer.is-expanded .submit-btn {
    min-height: 2.5rem;
  }

  .emoji-popover :deep(button.ui-icon-button),
  .submit-btn.is-compact-send {
    width: 2.5rem;
    min-width: 2.5rem;
    min-height: 2.5rem;
  }

  .comment-list > :deep(.comment-item) {
    contain-intrinsic-size: auto 7.5rem;
  }
}

@media (max-width: 420px) {
  .emoji-popover :deep(.ui-popover-content) {
    max-width: calc(100vw - 16px);
  }

  .composer:not(.is-expanded) {
    padding: .2rem .25rem .2rem .75rem;
    gap: .2rem;
  }
}
</style>
