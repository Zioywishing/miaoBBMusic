<script setup lang="ts">
import { computed, nextTick, onBeforeUnmount, ref, watch } from 'vue'
import { ChevronDown, ChevronUp, Heart, MessageSquare, Smile, ThumbsUp } from '@lucide/vue'
import BiliEmotePicker from '@/components/comments/BiliEmotePicker.vue'
import { parseCommentRichText } from '@/components/comments/richText'
import { copyTextToClipboard } from '@/utils/clipboard'
import { findClosestScrollSurface, scrollElementIntoClosestSurface } from '@/utils/scrollSurface'
import { UiButton, UiInlineMessage, UiPopover, UiSkeleton } from '@/components/ui'
import type { SubRepliesState } from '@/stores/comments'
import type { CommentModel } from '@/types/comments'

defineOptions({ name: 'CommentItem' })

export interface CommentReplyRequest {
  root: number
  parent: number
  memberName: string
}

export interface CommentImagePreviewRequest {
  images: string[]
  index: number
  triggerEl?: HTMLElement | null
}

const props = withDefaults(
  defineProps<{
    comment: CommentModel
    isSubReply?: boolean
    rootRpid?: number
    subReplies?: SubRepliesState | null
    expanded?: boolean
    activeReplyParent?: number | null
    replyDraft?: string
    replyPosting?: boolean
    replyError?: string | null
    likingRpids?: ReadonlySet<number>
    deletingRpids?: ReadonlySet<number>
    currentUserId?: string | null
    showBadges?: boolean
    focusedRpid?: number | null
  }>(),
  {
    isSubReply: false,
    rootRpid: 0,
    subReplies: null,
    expanded: false,
    activeReplyParent: null,
    replyDraft: '',
    replyPosting: false,
    replyError: null,
    currentUserId: null,
    showBadges: false,
    focusedRpid: null,
  },
)

const emit = defineEmits<{
  seek: [ms: number]
  like: [comment: CommentModel]
  delete: [comment: CommentModel]
  reply: [target: CommentReplyRequest]
  cancelReply: []
  'update:replyDraft': [value: string]
  submitReply: []
  expandReplies: [rootRpid: number]
  loadMoreReplies: [rootRpid: number]
  collapseReplies: [rootRpid: number]
  openUser: [mid: string]
  openVideo: [videoId: string]
  previewImage: [payload: CommentImagePreviewRequest]
}>()

const avatarBroken = ref(false)
const brokenEmotes = ref<Set<string>>(new Set())

function markEmoteBroken(url: string) {
  if (!url || brokenEmotes.value.has(url)) return
  const next = new Set(brokenEmotes.value)
  next.add(url)
  brokenEmotes.value = next
}

watch(
  () => props.comment.rpid,
  () => {
    brokenEmotes.value = new Set()
  },
)
const copyState = ref<'idle' | 'copied' | 'failed'>('idle')
let copyTimer: ReturnType<typeof setTimeout> | null = null

async function handleCopyComment() {
  const ok = await copyTextToClipboard(props.comment.message)
  copyState.value = ok ? 'copied' : 'failed'
  if (copyTimer) clearTimeout(copyTimer)
  copyTimer = setTimeout(() => {
    copyState.value = 'idle'
    copyTimer = null
  }, 1_500)
}

onBeforeUnmount(() => {
  if (copyTimer) {
    clearTimeout(copyTimer)
    copyTimer = null
  }
})
watch(
  () => props.comment.memberAvatar,
  () => {
    avatarBroken.value = false
  },
)

const segments = computed(() =>
  parseCommentRichText(props.comment.message, {
    emotes: props.comment.emotes,
    mentions: props.comment.mentions,
  }),
)

const avatarInitial = computed(() => {
  const trimmed = props.comment.memberName.trim()
  return trimmed ? trimmed.slice(0, 1).toUpperCase() : '?'
})

const relativeTimeLabel = computed(() => formatRelativeTime(props.comment.ctime))

const locationLabel = computed(() => {
  const raw = props.comment.location?.trim()
  if (!raw) return ''
  return raw.startsWith('IP属地') ? raw : `IP属地：${raw}`
})

const likeLabel = computed(() =>
  props.comment.likeCount > 0 ? formatCompactCount(props.comment.likeCount) : '赞',
)

const isLiking = computed(() => Boolean(props.likingRpids?.has(props.comment.rpid)))
const isDeleting = computed(() => Boolean(props.deletingRpids?.has(props.comment.rpid)))
const canDelete = computed(() =>
  Boolean(
    props.currentUserId &&
      props.comment.memberMid &&
      String(props.comment.memberMid) === String(props.currentUserId),
  ),
)
const confirmDeleteOpen = ref(false)
watch(
  [() => props.comment.rpid, canDelete] as const,
  () => {
    confirmDeleteOpen.value = false
  },
)

const isFocused = computed(
  () => typeof props.focusedRpid === 'number' && props.focusedRpid > 0 && props.comment.rpid === props.focusedRpid,
)
const isReplyOpen = computed(() => props.activeReplyParent === props.comment.rpid)
const replyFormRef = ref<HTMLFormElement | null>(null)
const replyTextareaRef = ref<HTMLTextAreaElement | null>(null)
const replyEmojiPopoverRef = ref<{ reposition: () => void } | null>(null)

function insertReplyEmote(token: string) {
  if (props.replyPosting) return
  const el = replyTextareaRef.value
  const current = props.replyDraft ?? ''
  if (el && typeof el.selectionStart === 'number' && typeof el.selectionEnd === 'number') {
    const start = el.selectionStart
    const end = el.selectionEnd
    const next = current.slice(0, start) + token + current.slice(end)
    emit('update:replyDraft', next)
    void nextTick(() => {
      const cursor = start + token.length
      el.focus({ preventScroll: true })
      el.setSelectionRange(cursor, cursor)
    })
  } else {
    emit('update:replyDraft', current + token)
    void nextTick(() => {
      el?.focus({ preventScroll: true })
    })
  }
}

watch(isReplyOpen, (open) => {
  if (!open) return
  void nextTick(() => {
    const form = replyFormRef.value
    if (!form) return
    scrollElementIntoClosestSurface(form, {
      block: 'center',
      paddingTop: 12,
      paddingBottom: 16,
      behavior: 'auto',
    })
    const textarea = form.querySelector<HTMLTextAreaElement>('textarea.reply-textarea')
    textarea?.focus({ preventScroll: true })
  })
})

const visibleReplies = computed<CommentModel[]>(() => {
  if (props.isSubReply) return []
  if (props.expanded && props.subReplies && props.subReplies.items.length > 0) {
    return props.subReplies.items
  }
  return props.comment.repliesPreview
})

const hasActiveReplyInThread = computed(
  () =>
    isReplyOpen.value
    || (
      !props.isSubReply
      && props.activeReplyParent !== null
      && visibleReplies.value.some((reply) => reply.rpid === props.activeReplyParent)
    ),
)

const hasRepliesBox = computed(
  () =>
    !props.isSubReply &&
    (visibleReplies.value.length > 0 || props.comment.replyCount > 0 || props.expanded),
)

const totalReplyCount = computed(() =>
  Math.max(props.comment.replyCount, props.subReplies?.total ?? 0),
)

function handleConfirmDelete() {
  if (!canDelete.value || isDeleting.value) return
  confirmDeleteOpen.value = false
  emit('delete', props.comment)
}

function triggerReply() {
  const resolvedRoot = props.isSubReply
    ? (props.comment.root || props.rootRpid || props.comment.rpid)
    : props.comment.rpid
  emit('reply', {
    root: resolvedRoot,
    parent: props.comment.rpid,
    memberName: props.comment.memberName,
  })
}

function handleOpenUser() {
  if (props.comment.memberMid) {
    emit('openUser', props.comment.memberMid)
  }
}

function onReplyInput(event: Event) {
  emit('update:replyDraft', (event.target as HTMLTextAreaElement).value)
}

function onReplyFocus(event: FocusEvent) {
  if (typeof window === 'undefined' || window.innerWidth > 999) return
  const target = event.target as HTMLElement | null
  if (!target || typeof target.getBoundingClientRect !== 'function') return
  const scrollTarget = replyFormRef.value ?? target
  const surface = findClosestScrollSurface(scrollTarget, 'y')
  const surfaceRect = surface?.getBoundingClientRect()
  const visibleTop = surfaceRect ? Math.max(0, surfaceRect.top) : 0
  const visibleBottom = surfaceRect
    ? Math.min(window.innerHeight, surfaceRect.bottom)
    : window.innerHeight
  const rect = target.getBoundingClientRect()
  if (rect.top < visibleTop + 12 || rect.bottom > visibleBottom - 16) {
    scrollElementIntoClosestSurface(scrollTarget, {
      block: 'center',
      paddingTop: 12,
      paddingBottom: 16,
      behavior: 'auto',
    })
  }
}

function formatCompactCount(count: number): string {
  if (count >= 100_000_000) return `${(count / 100_000_000).toFixed(1).replace(/\.0$/, '')}亿`
  if (count >= 10_000) return `${(count / 10_000).toFixed(1).replace(/\.0$/, '')}万`
  return String(count)
}

function formatRelativeTime(ctime: number): string {
  if (!ctime) return ''
  const timestampMs = ctime > 1_000_000_000_000 ? ctime : ctime * 1000
  const diffSec = Math.floor((Date.now() - timestampMs) / 1000)
  if (diffSec < 60) return '刚刚'
  if (diffSec < 3600) return `${Math.floor(diffSec / 60)}分钟前`
  if (diffSec < 86400) return `${Math.floor(diffSec / 3600)}小时前`
  if (diffSec < 86400 * 7) return `${Math.floor(diffSec / 86400)}天前`
  const date = new Date(timestampMs)
  const y = date.getFullYear()
  const m = String(date.getMonth() + 1).padStart(2, '0')
  const d = String(date.getDate()).padStart(2, '0')
  return `${y}-${m}-${d}`
}
</script>

<template>
  <article
    class="comment-item"
    :class="{ 'is-sub': isSubReply, 'is-focused': isFocused, 'is-replying': hasActiveReplyInThread }"
    :data-rpid="comment.rpid"
    :data-comment-rpid="comment.rpid"
  >
    <button
      type="button"
      class="avatar-btn"
      :class="{ 'is-sub': isSubReply }"
      :aria-label="`查看 ${comment.memberName} 的空间`"
      :disabled="!comment.memberMid"
      @click="handleOpenUser"
    >
      <img
        v-if="comment.memberAvatar && !avatarBroken"
        :src="comment.memberAvatar"
        :alt="comment.memberName"
        loading="lazy"
        decoding="async"
        class="avatar-img"
        @error="avatarBroken = true"
      />
      <span v-else class="avatar-fallback" aria-hidden="true">{{ avatarInitial }}</span>
    </button>

    <div class="comment-body">
      <header class="comment-header">
        <button
          type="button"
          class="author-name"
          :disabled="!comment.memberMid"
          @click="handleOpenUser"
        >
          {{ comment.memberName }}
        </button>
        <span v-if="comment.isUp" class="tag-up">UP</span>
        <span v-if="comment.isPinned" class="tag-pin">置顶</span>
        <span v-if="showBadges && comment.memberLevel > 0" class="tag-lv">LV{{ comment.memberLevel }}</span>
      </header>

      <p class="comment-message">
        <template v-for="(segment, index) in segments" :key="index">
          <span v-if="segment.type === 'text'" class="seg-text">{{ segment.text }}</span>
          <template v-else-if="segment.type === 'emote'">
            <img
              v-if="!brokenEmotes.has(segment.url)"
              class="seg-emote"
              :class="{ 'is-large': segment.size === 2 }"
              :src="segment.url"
              :alt="segment.text"
              :title="segment.text"
              loading="lazy"
              decoding="async"
              @error="markEmoteBroken(segment.url)"
            />
            <span v-else class="seg-emote-fallback">{{ segment.text }}</span>
          </template>
          <button
            v-else-if="segment.type === 'mention' && segment.mid"
            type="button"
            class="seg-mention mention-jump"
            :aria-label="`前往 ${segment.name} 空间`"
            data-testid="comment-mention-jump"
            :data-mid="segment.mid"
            @click.stop="emit('openUser', segment.mid)"
          >
            {{ segment.text }}
          </button>
          <span v-else-if="segment.type === 'mention'" class="seg-mention">{{ segment.text }}</span>
          <button
            v-else-if="segment.type === 'timestamp'"
            type="button"
            class="timestamp-jump"
            :aria-label="`跳转到 ${segment.text}`"
            @click="emit('seek', segment.ms)"
          >
            {{ segment.text }}
          </button>
          <button
            v-else-if="segment.type === 'videoRef'"
            type="button"
            class="video-ref-jump"
            :aria-label="`打开视频 ${segment.videoId}`"
            data-testid="comment-video-ref"
            @click="emit('openVideo', segment.videoId)"
          >
            {{ segment.text }}
          </button>
        </template>
      </p>

      <div v-if="comment.pictures.length" class="comment-pictures">
        <button
          v-for="(pic, idx) in comment.pictures"
          :key="`${pic}-${idx}`"
          type="button"
          class="picture-thumb"
          :aria-label="`查看评论图片 ${idx + 1}`"
          @click="emit('previewImage', { images: [...comment.pictures], index: idx, triggerEl: $event.currentTarget as HTMLElement | null })"
        >
          <img :src="pic" alt="评论图片" loading="lazy" decoding="async" />
        </button>
      </div>

      <p
        v-if="comment.upLiked"
        class="up-liked-note"
        data-testid="comment-up-liked"
      >
        <Heart class="up-liked-icon" aria-hidden="true" />
        <span>UP 觉得很赞</span>
      </p>

      <footer class="comment-meta">
        <span v-if="relativeTimeLabel || (showBadges && locationLabel)" class="meta-stamp">
          <span v-if="relativeTimeLabel" class="meta-text">{{ relativeTimeLabel }}</span>
          <span v-if="relativeTimeLabel && showBadges && locationLabel" class="meta-dot" aria-hidden="true">·</span>
          <span v-if="showBadges && locationLabel" class="meta-text">{{ locationLabel }}</span>
        </span>
        <div class="meta-actions">
        <button
          type="button"
          class="action-btn like-btn"
          :class="{ active: comment.liked }"
          :aria-pressed="comment.liked"
          :aria-label="comment.liked ? '取消点赞评论' : '点赞评论'"
          :disabled="isLiking"
          @click="emit('like', comment)"
        >
          <ThumbsUp :fill="comment.liked ? 'currentColor' : 'none'" />
          <span>{{ likeLabel }}</span>
        </button>
        <button
          type="button"
          class="action-btn reply-btn"
          :class="{ active: isReplyOpen }"
          :aria-expanded="isReplyOpen"
          aria-label="回复评论"
          @click="triggerReply"
        >
          <MessageSquare />
          <span>回复</span>
        </button>
        <button
          type="button"
          class="action-btn copy-btn"
          :class="{ 'is-copied': copyState === 'copied', 'is-copy-failed': copyState === 'failed' }"
          aria-label="复制评论内容"
          data-testid="comment-copy-btn"
          @click="handleCopyComment"
        >
          <span>{{ copyState === 'copied' ? '已复制' : copyState === 'failed' ? '复制失败' : '复制' }}</span>
        </button>
        <span class="sr-only" role="status" aria-live="polite">
          {{ copyState === 'copied' ? '已复制评论' : copyState === 'failed' ? '复制评论失败' : '' }}
        </span>
        <template v-if="canDelete">
          <button
            v-if="!confirmDeleteOpen"
            type="button"
            class="action-btn delete-btn"
            aria-label="删除评论"
            :disabled="isDeleting"
            @click="confirmDeleteOpen = true"
          >
            <span>删除</span>
          </button>
          <span v-else class="delete-confirm" role="group" aria-label="确认删除评论">
            <button
              type="button"
              class="action-btn delete-confirm-btn"
              :disabled="isDeleting"
              @click="handleConfirmDelete"
            >
              确认删除
            </button>
            <button
              type="button"
              class="action-btn delete-cancel-btn"
              :disabled="isDeleting"
              @click="confirmDeleteOpen = false"
            >
              取消
            </button>
          </span>
        </template>
        </div>
      </footer>

      <form
        v-if="isReplyOpen"
        ref="replyFormRef"
        class="reply-composer"
        @submit.prevent="emit('submitReply')"
      >
        <p class="reply-context-hint" data-testid="reply-context-hint">回复 @{{ comment.memberName }}</p>
        <textarea
          ref="replyTextareaRef"
          class="reply-textarea"
          rows="2"
          :value="replyDraft"
          placeholder="写下你的回复…"
          :aria-label="`回复 ${comment.memberName}`"
          :disabled="replyPosting"
          @input="onReplyInput"
          @focus="onReplyFocus"
          @keydown.escape.stop.prevent="emit('cancelReply')"
          @keydown.ctrl.enter.stop.prevent="emit('submitReply')"
          @keydown.meta.enter.stop.prevent="emit('submitReply')"
        />
        <UiInlineMessage v-if="replyError" error>{{ replyError }}</UiInlineMessage>
        <div class="reply-composer-actions">
          <div class="reply-composer-tools" @mousedown.prevent>
            <UiPopover
              ref="replyEmojiPopoverRef"
              label="选择回复表情"
              align="left"
              :collision-anchor="replyFormRef"
              class="reply-emoji-popover"
              data-testid="reply-emoji-popover"
            >
              <template #trigger><Smile aria-hidden="true" /></template>
              <BiliEmotePicker
                @select="insertReplyEmote"
                @layout-change="replyEmojiPopoverRef?.reposition()"
              />
            </UiPopover>
          </div>
          <div class="reply-composer-submit-group">
            <UiButton class="text-button" :disabled="replyPosting" @click="emit('cancelReply')">取消</UiButton>
            <UiButton
              type="submit"
              class="primary reply-submit"
              :loading="replyPosting"
              :disabled="!replyDraft.trim() || replyPosting"
            >
              发送回复
            </UiButton>
          </div>
        </div>
      </form>

      <div v-if="hasRepliesBox" class="sub-replies">
        <CommentItem
          v-for="sub in visibleReplies"
          :key="sub.rpid"
          :comment="sub"
          is-sub-reply
          :root-rpid="comment.rpid"
          :active-reply-parent="activeReplyParent"
          :reply-draft="replyDraft"
          :reply-posting="replyPosting"
          :reply-error="replyError"
          :liking-rpids="likingRpids"
          :deleting-rpids="deletingRpids"
          :current-user-id="currentUserId"
          :show-badges="showBadges"
          :focused-rpid="focusedRpid"
          @seek="emit('seek', $event)"
          @like="emit('like', $event)"
          @delete="emit('delete', $event)"
          @reply="emit('reply', $event)"
          @cancel-reply="emit('cancelReply')"
          @update:reply-draft="emit('update:replyDraft', $event)"
          @submit-reply="emit('submitReply')"
          @open-user="emit('openUser', $event)"
          @open-video="emit('openVideo', $event)"
          @preview-image="emit('previewImage', $event)"
        />

        <div v-if="expanded && subReplies?.loading" class="sub-replies-skeleton">
          <UiSkeleton :lines="2" label="正在加载回复" />
        </div>

        <div v-if="expanded && subReplies?.error" class="sub-replies-error">
          <UiInlineMessage error>{{ subReplies.error }}</UiInlineMessage>
          <UiButton
            class="text-button sub-action-btn"
            @click="emit('expandReplies', comment.rpid)"
          >
            重试
          </UiButton>
        </div>

        <div class="sub-replies-controls">
          <button
            v-if="!expanded && totalReplyCount > 0"
            type="button"
            class="sub-toggle-btn"
            @click="emit('expandReplies', comment.rpid)"
          >
            <span>查看全部 {{ totalReplyCount }} 条回复</span>
            <ChevronDown />
          </button>
          <template v-else-if="expanded">
            <button
              v-if="subReplies?.hasMore && !subReplies.loading"
              type="button"
              class="sub-toggle-btn"
              @click="emit('loadMoreReplies', comment.rpid)"
            >
              <span>加载更多回复</span>
              <ChevronDown />
            </button>
            <button
              type="button"
              class="sub-toggle-btn"
              @click="emit('collapseReplies', comment.rpid)"
            >
              <span>收起</span>
              <ChevronUp />
            </button>
          </template>
        </div>
      </div>
    </div>
  </article>
</template>

<style scoped>
.comment-item {
  display: grid;
  grid-template-columns: 2rem minmax(0, 1fr);
  gap: .65rem;
  padding: .85rem .15rem;
  border-bottom: 1px solid var(--border-subtle);
  scroll-margin-top: 4rem;
}

.comment-item.is-focused {
  position: relative;
  margin-inline: -0.625rem;
  padding-inline: 0.625rem;
  border-radius: var(--radius-xs, 6px);
  animation: comment-focus-fade 2.4s var(--motion-easing) forwards;
}

.comment-item.is-sub.is-focused {
  margin-inline: -0.5rem;
  padding-inline: 0.5rem;
}

@keyframes comment-focus-fade {
  0% {
    background-color: var(--accent-soft);
    box-shadow: inset 2px 0 0 var(--accent);
  }
  65% {
    background-color: var(--accent-soft);
    box-shadow: inset 2px 0 0 var(--accent);
  }
  100% {
    background-color: transparent;
    box-shadow: inset 2px 0 0 transparent;
  }
}

@media (prefers-reduced-motion: reduce) {
  .comment-item.is-focused {
    animation: none;
    background-color: var(--accent-soft);
    box-shadow: inset 2px 0 0 var(--accent);
  }
}

.comment-item.is-sub {
  grid-template-columns: 1.65rem minmax(0, 1fr);
  gap: .5rem;
  padding: .55rem 0;
  border-bottom: 1px solid var(--border-subtle);
}

.comment-item.is-sub .reply-btn svg {
  display: none;
}

.comment-item.is-sub .comment-meta {
  gap: .15rem .3rem;
  font-size: .72rem;
}

.comment-item.is-sub .meta-actions {
  gap: .2rem;
}

.comment-item.is-sub .action-btn {
  padding: .2rem .22rem;
}

.comment-item.is-sub .action-btn {
  gap: .2rem;
  padding: .2rem .25rem;
}

.comment-item.is-sub:last-of-type {
  border-bottom: 0;
}

.avatar-btn {
  display: grid;
  place-items: center;
  width: 2rem;
  height: 2rem;
  min-height: 2rem;
  padding: 0;
  border: 1px solid var(--border-inner);
  border-radius: 50%;
  overflow: hidden;
  background: var(--surface-2);
  color: var(--muted);
  flex-shrink: 0;
  cursor: pointer;
}

.avatar-btn.is-sub {
  width: 1.65rem;
  height: 1.65rem;
  min-height: 1.65rem;
}

.avatar-img {
  display: block;
  width: 100%;
  height: 100%;
  object-fit: cover;
}

.avatar-fallback {
  font-size: .74rem;
  font-weight: 600;
  line-height: 1;
}

.comment-body {
  min-width: 0;
  display: grid;
  gap: .3rem;
}

.comment-header {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: .35rem;
}

.author-name {
  min-height: 1.35rem;
  padding: 0;
  border: 0;
  border-radius: 0;
  background: transparent;
  color: var(--ink);
  font-size: var(--text-meta, .8125rem);
  font-weight: 600;
  text-align: left;
  cursor: pointer;
}

.author-name:hover:not(:disabled) {
  background: transparent;
  text-decoration: underline;
  text-decoration-color: var(--border-strong);
  text-underline-offset: .2em;
}

.tag-up {
  display: inline-flex;
  align-items: center;
  padding: .06rem .38rem;
  border-radius: var(--radius-xs, 6px);
  background: var(--surface-2);
  color: var(--ink-secondary);
  font-size: .6875rem;
  font-weight: 600;
  letter-spacing: .02em;
  line-height: 1.35;
}

.tag-pin {
  display: inline-flex;
  align-items: center;
  padding: .06rem .38rem;
  border: 1px solid var(--border-subtle);
  border-radius: var(--radius-xs, 6px);
  background: var(--surface-2);
  color: var(--ink-secondary);
  font-size: .6875rem;
  font-weight: 550;
  line-height: 1.35;
}

.tag-lv {
  display: inline-flex;
  align-items: center;
  padding: .05rem .32rem;
  border-radius: var(--radius-xs, 6px);
  background: var(--surface-2);
  color: var(--muted);
  font-size: .6875rem;
  font-variant-numeric: tabular-nums;
  line-height: 1.35;
}

.comment-message {
  margin: 0;
  font-size: .84375rem;
  line-height: 1.58;
  color: var(--ink);
  white-space: pre-wrap;
  overflow-wrap: anywhere;
}

.comment-item.is-sub .comment-message {
  font-size: var(--text-meta, .8125rem);
  color: var(--ink-secondary);
}

.seg-emote {
  display: inline-block;
  width: auto;
  height: 1.35em;
  vertical-align: -.25em;
  margin: 0 .08em;
}

.seg-emote.is-large {
  height: 2.35em;
  vertical-align: -.45em;
  margin: .12em .14em;
}

.seg-emote-fallback {
  color: var(--muted);
  font-size: .92em;
}

.seg-mention {
  color: var(--ink);
  font-weight: 550;
}

.mention-jump {
  display: inline;
  padding: 0;
  margin: 0;
  border: 0;
  border-radius: 3px;
  background: transparent;
  color: var(--accent-ink);
  font: inherit;
  font-weight: 550;
  line-height: inherit;
  text-align: left;
  text-decoration: none;
  overflow-wrap: anywhere;
  word-break: break-word;
  cursor: pointer;
  transition: color var(--motion-duration) var(--motion-easing),
    opacity var(--motion-duration) var(--motion-easing);
}

.mention-jump:hover {
  text-decoration: underline;
  text-underline-offset: 2px;
  text-decoration-thickness: 1px;
}

.mention-jump:active {
  opacity: .72;
}

.mention-jump:focus-visible {
  outline: 2px solid var(--focus);
  outline-offset: 2px;
}

.timestamp-jump,
.video-ref-jump {
  display: inline-flex;
  align-items: center;
  min-height: 1.4rem;
  padding: .04rem .38rem;
  margin: 0 .1em;
  border: 0;
  border-radius: var(--radius-xs, 6px);
  background: var(--surface-2);
  color: var(--ink);
  font-size: .82em;
  font-weight: 500;
  font-variant-numeric: tabular-nums;
  line-height: 1.35;
  vertical-align: baseline;
  cursor: pointer;
  transition:
    background var(--motion-duration) var(--motion-easing),
    opacity var(--motion-duration) var(--motion-easing);
}

.video-ref-jump {
  font-family: var(--font-mono);
}

.timestamp-jump:hover,
.video-ref-jump:hover {
  background: var(--surface-hover);
}

.timestamp-jump:active,
.video-ref-jump:active {
  opacity: .76;
}

.timestamp-jump:focus-visible,
.video-ref-jump:focus-visible {
  outline: 2px solid var(--focus);
  outline-offset: 2px;
}

.comment-pictures {
  display: flex;
  flex-wrap: wrap;
  gap: .45rem;
  margin-top: .15rem;
}

.picture-thumb {
  width: 5.25rem;
  height: 5.25rem;
  min-height: 5.25rem;
  padding: 0;
  border: 1px solid var(--border-inner);
  border-radius: 8px;
  overflow: hidden;
  background: var(--surface-2);
  cursor: pointer;
}

.picture-thumb img {
  display: block;
  width: 100%;
  height: 100%;
  object-fit: cover;
}

.up-liked-note {
  display: inline-flex;
  align-items: center;
  gap: .28rem;
  width: fit-content;
  margin: .05rem 0 0;
  padding: .12rem .5rem;
  border: 0;
  border-radius: var(--radius-pill, 999px);
  background: var(--surface-2);
  color: var(--muted);
  font-size: .72rem;
  font-weight: 500;
  line-height: 1.35;
}

.up-liked-icon {
  width: .72rem;
  height: .72rem;
  color: var(--accent);
  flex-shrink: 0;
}

/* ── Single-Row Comment Footer (No orphan wraps at 320px) ─────────── */
.comment-meta {
  display: flex;
  align-items: center;
  flex-wrap: wrap;
  gap: .15rem .35rem;
  min-width: 0;
  margin-top: .1rem;
  font-size: var(--text-micro, .75rem);
  color: var(--muted);
  font-variant-numeric: tabular-nums;
}

.meta-stamp {
  display: inline-flex;
  align-items: center;
  gap: .25rem;
  min-width: 0;
  white-space: nowrap;
  flex: 0 0 auto;
}

.meta-text {
  flex-shrink: 0;
  white-space: nowrap;
  font-variant-numeric: tabular-nums;
}

.meta-dot {
  color: var(--ink-tertiary);
  flex-shrink: 0;
}

.meta-actions {
  display: inline-flex;
  align-items: center;
  flex-wrap: nowrap;
  gap: .15rem;
  flex-shrink: 0;
}

.action-btn {
  display: inline-flex;
  align-items: center;
  gap: .25rem;
  min-height: 2rem;
  padding: .2rem .4rem;
  border: 0;
  border-radius: var(--radius-xs, 6px);
  background: transparent;
  color: var(--muted);
  font-size: var(--text-micro, .75rem);
  font-variant-numeric: tabular-nums;
  white-space: nowrap;
  cursor: pointer;
  transition:
    background var(--motion-duration) var(--motion-easing),
    color var(--motion-duration) var(--motion-easing),
    opacity var(--motion-duration) var(--motion-easing);
}

.action-btn:hover:not(:disabled) {
  background: var(--surface-2);
  color: var(--ink);
}

.action-btn:active:not(:disabled) {
  background: var(--surface-hover);
  opacity: .78;
}

.action-btn.active {
  color: var(--ink);
  font-weight: 600;
}

.like-btn.active {
  color: var(--accent-ink);
}

.like-btn.active svg {
  color: var(--accent);
}

.action-btn svg {
  width: .82rem;
  height: .82rem;
  flex-shrink: 0;
}

.copy-btn {
  min-width: 2.6em;
  justify-content: center;
}

.copy-btn.is-copied {
  color: var(--ink);
  font-weight: 600;
}

.copy-btn.is-copy-failed {
  color: var(--danger);
}

.delete-btn:hover:not(:disabled),
.delete-confirm-btn {
  color: var(--danger);
}

.delete-confirm-btn:hover:not(:disabled) {
  background: var(--danger-soft);
  color: var(--danger);
}

.delete-confirm {
  display: inline-flex;
  align-items: center;
  gap: .15rem;
}

.sr-only {
  position: absolute;
  width: 1px;
  height: 1px;
  padding: 0;
  margin: -1px;
  overflow: hidden;
  clip: rect(0, 0, 0, 0);
  white-space: nowrap;
  border: 0;
}

/* ── Rounded Surface-2 Sub-Reply Composer ─────────────────────────── */
.reply-composer {
  display: grid;
  gap: .45rem;
  margin-top: .35rem;
  padding: .6rem .75rem;
  border: 1px solid var(--border-subtle);
  border-radius: var(--radius-md, 12px);
  background: var(--surface-2);
  min-width: 0;
  transition: border-color var(--motion-duration) var(--motion-easing);
}

.reply-composer:focus-within {
  border-color: var(--border-strong);
}

.reply-context-hint {
  margin: 0;
  font-size: var(--text-micro, .75rem);
  color: var(--muted);
  line-height: 1.4;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.reply-textarea {
  display: block;
  width: 100%;
  min-width: 0;
  min-height: 3rem;
  padding: .2rem 0;
  border: 0;
  border-radius: 0;
  background: transparent;
  color: var(--ink);
  font: inherit;
  font-size: var(--text-body, .875rem);
  line-height: 1.5;
  resize: vertical;
}

.reply-textarea::placeholder {
  color: var(--ink-tertiary);
}

.reply-textarea:focus {
  outline: none;
}

.reply-composer-actions {
  display: flex;
  justify-content: space-between;
  align-items: center;
  gap: .5rem;
  padding-top: .35rem;
  border-top: 1px solid var(--border-subtle);
  min-width: 0;
}

.reply-composer-tools {
  display: inline-flex;
  align-items: center;
  flex-shrink: 0;
}

.reply-composer-submit-group {
  display: inline-flex;
  align-items: center;
  gap: .4rem;
  flex-shrink: 0;
}

.reply-emoji-popover :deep(.ui-popover-content) {
  padding: .25rem;
  overflow: clip;
  max-width: calc(100vw - 16px);
}

.reply-emoji-popover :deep(button.ui-icon-button) {
  width: 2.125rem;
  min-width: 2.125rem;
  height: 2.125rem;
  min-height: 2.125rem;
  padding: .3rem;
  border-radius: var(--radius-pill, 999px);
  color: var(--muted);
}

.reply-emoji-popover :deep(button.ui-icon-button svg) {
  width: 1rem;
  height: 1rem;
}

.reply-emoji-popover :deep(button.ui-icon-button:hover) {
  background: var(--surface-hover);
  color: var(--ink);
}

.reply-submit {
  min-height: 2rem;
  padding: .25rem .85rem;
  font-size: var(--text-meta, .8125rem);
}

/* ── Sub-Replies Thread Guide ─────────────────────────────────────── */
.sub-replies {
  margin-top: .45rem;
  margin-left: .1rem;
  padding: .1rem 0 .15rem .75rem;
  border-left: 2px solid var(--border-strong);
  background: transparent;
}

.sub-replies-skeleton {
  padding: .5rem 0;
}

.sub-replies-error {
  display: flex;
  align-items: center;
  gap: .5rem;
  padding: .35rem 0;
}

.sub-replies-controls {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: .6rem;
  padding-top: .15rem;
}

.sub-toggle-btn {
  display: inline-flex;
  align-items: center;
  gap: .25rem;
  min-height: 2.125rem;
  padding: .2rem .5rem;
  margin-left: -.5rem;
  border: 0;
  border-radius: var(--radius-pill, 999px);
  background: transparent;
  color: var(--muted);
  font-size: var(--text-micro, .75rem);
  font-weight: 500;
  cursor: pointer;
}

.sub-toggle-btn:hover:not(:disabled) {
  background: var(--surface-2);
  color: var(--ink);
}

.sub-toggle-btn:active:not(:disabled) {
  opacity: .76;
}

@media (max-width: 999px) {
  .reply-composer,
  .reply-textarea {
    scroll-margin-top: 16rem;
    scroll-margin-bottom: 5rem;
  }
}

@media (max-width: 600px), (pointer: coarse) {
  .action-btn {
    min-height: 2.5rem;
    padding: .25rem .32rem;
  }

  .sub-toggle-btn {
    min-height: 2.5rem;
  }

  .reply-emoji-popover :deep(button.ui-icon-button) {
    width: 2.5rem;
    min-width: 2.5rem;
    height: 2.5rem;
    min-height: 2.5rem;
  }
}

@media (max-width: 420px) {
  .comment-meta {
    gap: .25rem;
  }

  .meta-actions {
    gap: .1rem;
  }

  .reply-btn svg {
    display: none;
  }

  .action-btn {
    gap: .2rem;
    padding: .2rem .25rem;
    font-size: .72rem;
  }

  .action-btn svg {
    width: .78rem;
    height: .78rem;
  }

  .sub-replies {
    margin-left: 0;
    padding-left: .65rem;
  }

  .comment-item.is-sub {
    grid-template-columns: 1.5rem minmax(0, 1fr);
    gap: .45rem;
  }

  .avatar-btn.is-sub {
    width: 1.5rem;
    height: 1.5rem;
    min-height: 1.5rem;
  }

  .reply-emoji-popover :deep(button.ui-icon-button) {
    width: 2.25rem;
    min-width: 2.25rem;
    height: 2.25rem;
    min-height: 2.25rem;
  }

  .reply-composer-submit-group {
    gap: .25rem;
  }
}
</style>
