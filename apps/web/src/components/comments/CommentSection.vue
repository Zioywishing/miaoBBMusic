<script setup lang="ts">
import { computed, nextTick, onBeforeUnmount, ref, watch } from 'vue'
import { useRouter } from 'vue-router'
import { Smile, RotateCcw } from '@lucide/vue'
import CommentItem, { type CommentReplyRequest } from '@/components/comments/CommentItem.vue'
import ModalDialog from '@/components/ModalDialog.vue'
import {
  UiButton,
  UiEmptyState,
  UiInlineMessage,
  UiPopover,
  UiSegmented,
  UiSkeleton,
  type UiOption,
} from '@/components/ui'
import { useServices } from '@/services/context'
import { useAuthStore } from '@/stores/auth'
import { useCommentsStore } from '@/stores/comments'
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

const SORT_OPTIONS: UiOption[] = [
  { value: 'hot', label: '按热度' },
  { value: 'time', label: '按时间' },
]

const props = defineProps<{
  videoId: string
  aid?: number | null
}>()

const emit = defineEmits<{
  seek: [ms: number]
}>()

const services = useServices()
const commentsStore = useCommentsStore()
const authStore = useAuthStore()
const router = useRouter()

const composerRef = ref<HTMLTextAreaElement | null>(null)
const loadMoreSentinel = ref<HTMLElement | null>(null)
const draft = ref('')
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
const lightboxImage = ref<string | null>(null)

let listIntent = 0
let disposed = false
let observer: IntersectionObserver | null = null

const isAuthenticated = computed(() => authStore.status === 'authenticated')
const commentsState = computed(() => commentsStore.byVideo[props.videoId] ?? null)
const currentSort = computed<CommentSort>(() => commentsState.value?.sort ?? 'hot')
const totalCount = computed(() => commentsState.value?.total ?? 0)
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
  if (!id) return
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

function handleSortChange(value: string | number) {
  const nextSort: CommentSort = value === 'time' ? 'time' : 'hot'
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
  const message = replyDraft.value.trim()
  if (!target || !message || replyPosting.value) return
  if (!isAuthenticated.value) {
    actionNotice.value = '登录后即可发表评论、点赞和回复'
    actionNoticeNeedsLogin.value = true
    return
  }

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
    const needsExpand = Boolean(rootComment && rootComment.repliesPreview.length >= 3 && !expandedRoots.value[target.root])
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

function setupObserver() {
  observer?.disconnect()
  observer = null
  const el = loadMoreSentinel.value
  if (!el || typeof IntersectionObserver === 'undefined') return
  observer = new IntersectionObserver(
    (entries) => {
      if (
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
  () => props.videoId,
  (id) => {
    draft.value = ''
    postError.value = ''
    actionNotice.value = ''
    actionNoticeNeedsLogin.value = false
    replyTarget.value = null
    replyDraft.value = ''
    replyError.value = ''
    expandedRoots.value = {}
    lightboxImage.value = null
    if (!id) return
    const existing = commentsStore.byVideo[id]
    if (!existing || existing.status === 'idle' || existing.status === 'error') {
      void loadComments(existing?.sort ?? 'hot', false)
    }
  },
  { immediate: true },
)

onBeforeUnmount(() => {
  disposed = true
  listIntent++
  observer?.disconnect()
  observer = null
})
</script>

<template>
  <section class="comment-section" aria-label="评论区">
    <header class="section-header">
      <h2>评论 <span class="count">{{ totalCount }}</span></h2>
      <UiSegmented
        aria-label="评论排序"
        :model-value="currentSort"
        :items="SORT_OPTIONS"
        @change="handleSortChange"
      />
    </header>

    <form
      v-if="isAuthenticated"
      class="composer"
      @submit.prevent="submitComment"
    >
      <textarea
        ref="composerRef"
        v-model="draft"
        class="ui-field composer-input"
        rows="2"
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
          :disabled="!draft.trim() || posting"
        >
          发表评论
        </UiButton>
      </div>
      <UiInlineMessage v-if="postError" error>{{ postError }}</UiInlineMessage>
    </form>

    <div v-else class="login-prompt">
      <span>登录后即可发表评论、点赞和回复</span>
      <UiButton class="primary" @click="goToLogin">去登录</UiButton>
    </div>

    <div v-if="actionNotice" class="action-notice" role="status">
      <span>{{ actionNotice }}</span>
      <UiButton v-if="actionNoticeNeedsLogin" class="notice-login-btn" @click="goToLogin">去登录</UiButton>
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
      <CommentItem
        v-for="item in displayComments"
        :key="item.rpid"
        :comment="item"
        :sub-replies="commentsState?.replies[item.rpid] ?? null"
        :expanded="Boolean(expandedRoots[item.rpid])"
        :active-reply-parent="replyTarget?.parent ?? null"
        :reply-draft="replyDraft"
        :reply-posting="replyPosting"
        :reply-error="replyError"
        :liking-rpids="likingRpids"
        @seek="emit('seek', $event)"
        @like="handleLike"
        @reply="handleOpenReply"
        @cancel-reply="cancelReply"
        @update:reply-draft="replyDraft = $event"
        @submit-reply="submitReply"
        @expand-replies="handleExpandReplies"
        @load-more-replies="handleLoadMoreReplies"
        @collapse-replies="handleCollapseReplies"
        @open-user="openUserSpace"
        @preview-image="lightboxImage = $event"
      />

      <div v-if="loadMoreError" class="load-more-error">
        <UiInlineMessage error>{{ loadMoreError }}</UiInlineMessage>
        <UiButton @click="loadComments(currentSort, true)">重试加载</UiButton>
      </div>

      <div v-if="canLoadMore" ref="loadMoreSentinel" class="load-more-row">
        <UiButton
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
      <ModalDialog v-if="lightboxImage" title="查看图片" @close="lightboxImage = null">
        <div class="lightbox-body">
          <img :src="lightboxImage" alt="评论原图" class="lightbox-image" />
        </div>
      </ModalDialog>
    </Transition>
  </section>
</template>

<style scoped>
.comment-section {
  display: grid;
  gap: 1rem;
  margin-top: 1.5rem;
}

.section-header {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  justify-content: space-between;
  gap: .75rem;
  padding-bottom: .75rem;
  border-bottom: 1px solid var(--line);
}

.section-header h2 {
  display: inline-flex;
  align-items: baseline;
  gap: .4rem;
  font-size: 1rem;
  font-weight: 600;
}

.section-header .count {
  font-size: .82rem;
  font-weight: 400;
  color: var(--muted);
  font-variant-numeric: tabular-nums;
}

.composer {
  display: grid;
  gap: .6rem;
}

.composer-input {
  resize: vertical;
  min-height: 4.25rem;
  font-size: .88rem;
  line-height: 1.55;
}

.composer-bar {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: .75rem;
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
  min-height: 2rem;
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
  font-size: .85rem;
}

.login-prompt {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  justify-content: space-between;
  gap: .75rem;
  padding: .85rem 1rem;
  border: 1px solid var(--line);
  border-radius: var(--ui-radius, .25rem);
  background: var(--soft);
  color: var(--muted);
  font-size: .85rem;
}

.action-notice {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  justify-content: space-between;
  gap: .6rem;
  padding: .65rem .85rem;
  border: 1px solid var(--line);
  border-radius: var(--ui-radius, .25rem);
  background: var(--soft);
  color: var(--ink);
  font-size: .8rem;
}

.notice-login-btn {
  min-height: 2rem;
  padding: .25rem .65rem;
  font-size: .78rem;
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

.comment-list {
  display: grid;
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
  padding-top: 1.25rem;
}

.list-end {
  padding-top: 1rem;
  color: var(--muted);
  font-size: .78rem;
  text-align: center;
}

.lightbox-body {
  display: flex;
  justify-content: center;
  align-items: center;
}

.lightbox-image {
  display: block;
  max-width: 100%;
  max-height: 68dvh;
  border-radius: var(--ui-radius, .25rem);
  object-fit: contain;
}
</style>
