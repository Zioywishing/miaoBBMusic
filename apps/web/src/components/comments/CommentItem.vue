<script setup lang="ts">
import { computed, onBeforeUnmount, ref, watch } from 'vue'
import { ChevronDown, ChevronUp, Heart, MessageSquare, ThumbsUp } from '@lucide/vue'
import { parseCommentRichText } from '@/components/comments/richText'
import { copyTextToClipboard } from '@/utils/clipboard'
import { UiButton, UiInlineMessage, UiSkeleton } from '@/components/ui'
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
  parseCommentRichText(props.comment.message, props.comment.emotes),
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

const isReplyOpen = computed(() => props.activeReplyParent === props.comment.rpid)

const visibleReplies = computed<CommentModel[]>(() => {
  if (props.isSubReply) return []
  if (props.expanded && props.subReplies && props.subReplies.items.length > 0) {
    return props.subReplies.items
  }
  return props.comment.repliesPreview
})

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
    :class="{ 'is-sub': isSubReply }"
    :data-rpid="comment.rpid"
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
        <span v-if="relativeTimeLabel" class="meta-text">{{ relativeTimeLabel }}</span>
        <span v-if="showBadges && locationLabel" class="meta-text">{{ locationLabel }}</span>
        <button
          type="button"
          class="action-btn"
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
          class="action-btn"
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
      </footer>

      <form
        v-if="isReplyOpen"
        class="reply-composer"
        @submit.prevent="emit('submitReply')"
      >
        <p class="reply-context-hint" data-testid="reply-context-hint">回复 @{{ comment.memberName }}</p>
        <textarea
          class="reply-textarea"
          rows="2"
          :value="replyDraft"
          placeholder="写下你的回复…"
          :aria-label="`回复 ${comment.memberName}`"
          :disabled="replyPosting"
          @input="onReplyInput"
          @keydown.escape.stop.prevent="emit('cancelReply')"
          @keydown.ctrl.enter.stop.prevent="emit('submitReply')"
          @keydown.meta.enter.stop.prevent="emit('submitReply')"
        />
        <UiInlineMessage v-if="replyError" error>{{ replyError }}</UiInlineMessage>
        <div class="reply-composer-actions">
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
  grid-template-columns: 2.25rem minmax(0, 1fr);
  gap: .75rem;
  padding: 1rem 0;
  border-bottom: 1px solid var(--line);
  contain: layout style;
  overflow-clip-margin: 6px;
}

.comment-item.is-sub {
  grid-template-columns: 1.65rem minmax(0, 1fr);
  gap: .55rem;
  padding: .55rem 0;
  border-bottom: 1px solid var(--line);
}

.comment-item.is-sub:last-of-type {
  border-bottom: 0;
}

.avatar-btn {
  width: 2.25rem;
  height: 2.25rem;
  min-height: 2.25rem;
  padding: 0;
  border: 1px solid var(--line);
  border-radius: 50%;
  overflow: hidden;
  background: var(--soft);
  color: var(--muted);
  flex-shrink: 0;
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
  font-size: .78rem;
  font-weight: 600;
  line-height: 1;
}

.comment-body {
  min-width: 0;
  display: grid;
  gap: .35rem;
}

.comment-header {
  display: flex;
  flex-wrap: wrap;
  align-items: baseline;
  gap: .4rem;
}

.author-name {
  min-height: 1.5rem;
  padding: 0;
  border: 0;
  border-radius: 0;
  background: transparent;
  color: var(--ink);
  font-size: .84rem;
  font-weight: 550;
  text-align: left;
}

.author-name:hover:not(:disabled) {
  background: transparent;
  text-decoration: underline;
}

.tag-up {
  font-size: .68rem;
  font-weight: 600;
  color: var(--ink);
  letter-spacing: .04em;
  background: var(--soft);
  padding: .04rem .3rem;
  border-radius: .2rem;
  line-height: 1.4;
}

.tag-pin {
  font-size: .7rem;
  font-weight: 550;
  color: var(--ink);
  letter-spacing: .02em;
}

.tag-lv {
  font-size: .7rem;
  color: var(--muted);
  font-variant-numeric: tabular-nums;
}

.comment-message {
  font-size: .88rem;
  line-height: 1.65;
  color: var(--ink);
  white-space: pre-wrap;
  overflow-wrap: anywhere;
}

.seg-text {
  white-space: pre-wrap;
}

.seg-emote {
  display: inline-block;
  width: auto;
  height: 1.35em;
  max-width: 3.5rem;
  max-height: 2.25rem;
  object-fit: contain;
  vertical-align: -0.22em;
  margin: 0 .1em;
}

.seg-emote.is-large {
  height: 2.15rem;
}

.seg-emote-fallback {
  color: var(--muted);
  font-size: .92em;
}

.seg-mention {
  color: var(--ink);
  font-weight: 550;
}

.timestamp-jump {
  display: inline-flex;
  align-items: center;
  min-height: 0;
  padding: 0 .15rem;
  margin: 0 .05rem;
  border: 0;
  border-radius: .15rem;
  background: transparent;
  color: var(--ink);
  font-size: .85em;
  font-variant-numeric: tabular-nums;
  line-height: 1.45;
  text-decoration: underline;
  text-decoration-color: var(--line);
  text-underline-offset: .22em;
  vertical-align: baseline;
  transition: text-decoration-color var(--motion-duration) var(--motion-easing), background var(--motion-duration) var(--motion-easing);
}

.timestamp-jump:hover {
  background: var(--soft);
  text-decoration-color: var(--ink);
}

.timestamp-jump:active:not(:disabled) {
  background: var(--soft);
  opacity: .78;
}

.video-ref-jump {
  display: inline;
  padding: .08rem .22rem;
  border: 0;
  border-radius: .2rem;
  background: transparent;
  color: var(--ink);
  font-family: ui-monospace, SFMono-Regular, Menlo, Monaco, Consolas, monospace;
  font-size: .88em;
  font-variant-numeric: tabular-nums;
  line-height: 1.45;
  text-decoration: underline;
  text-decoration-thickness: 1px;
  text-decoration-color: var(--line);
  text-underline-offset: .22em;
  cursor: pointer;
}

.video-ref-jump:hover {
  background: var(--soft);
  text-decoration-color: var(--ink);
}

.video-ref-jump:active:not(:disabled) {
  background: var(--soft);
  opacity: .72;
}

.copy-btn {
  min-width: 4.5em;
  justify-content: center;
}

.copy-btn.is-copied {
  color: var(--ink);
  font-weight: 550;
}

.copy-btn.is-copy-failed {
  color: var(--error, #b44137);
}

.comment-pictures {
  display: flex;
  flex-wrap: wrap;
  gap: .5rem;
  margin-top: .15rem;
}

.picture-thumb {
  width: 5.5rem;
  height: 5.5rem;
  min-height: 5.5rem;
  padding: 0;
  border: 1px solid var(--line);
  border-radius: var(--ui-radius, .25rem);
  overflow: hidden;
  background: var(--soft);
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
  gap: .25rem;
  margin-top: -.05rem;
  color: var(--muted);
  font-size: .72rem;
  font-weight: 500;
  line-height: 1.4;
}

.up-liked-icon {
  width: .72rem;
  height: .72rem;
  flex-shrink: 0;
  opacity: .85;
}

.comment-meta {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: .15rem .75rem;
  font-size: .75rem;
  color: var(--muted);
}

.meta-text {
  font-variant-numeric: tabular-nums;
}

.action-btn {
  display: inline-flex;
  align-items: center;
  gap: .3rem;
  min-height: 2.5rem;
  padding: .25rem .45rem;
  margin: -.35rem 0 -.35rem -.35rem;
  border: 0;
  border-radius: var(--ui-radius, .25rem);
  background: transparent;
  color: var(--muted);
  font-size: .76rem;
  font-variant-numeric: tabular-nums;
  transition: background var(--motion-duration) var(--motion-easing), color var(--motion-duration) var(--motion-easing), opacity var(--motion-duration) var(--motion-easing);
}

.action-btn:hover:not(:disabled) {
  background: var(--soft);
  color: var(--ink);
}

.action-btn:active:not(:disabled) {
  background: var(--soft);
  opacity: .78;
}

.action-btn.active {
  color: var(--ink);
  font-weight: 600;
}

.action-btn svg {
  width: .9rem;
  height: .9rem;
}

.reply-composer {
  display: grid;
  gap: .45rem;
  margin-top: .35rem;
  padding: .25rem 0;
  min-width: 0;
}

.reply-context-hint {
  font-size: .74rem;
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
  min-height: 3.25rem;
  padding: .45rem 0;
  border: 0;
  border-bottom: 1px solid var(--line);
  border-radius: 0;
  background: transparent;
  color: var(--ink);
  font: inherit;
  font-size: .84rem;
  line-height: 1.55;
  resize: vertical;
  transition: border-color var(--motion-duration) var(--motion-easing);
}

.reply-textarea:focus {
  outline: none;
  border-bottom-color: var(--ink);
}

.reply-composer-actions {
  display: flex;
  justify-content: flex-end;
  align-items: center;
  gap: .5rem;
}

.reply-submit {
  font-size: .82rem;
}

.sub-replies {
  margin-top: .4rem;
  margin-left: .2rem;
  padding: .1rem 0 .15rem .9rem;
  border-left: 1px solid var(--line);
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
  gap: .75rem;
  padding-top: .15rem;
}

.sub-toggle-btn {
  display: inline-flex;
  align-items: center;
  gap: .25rem;
  min-height: 2.5rem;
  padding: .2rem .3rem;
  margin-left: -.3rem;
  border: 0;
  border-radius: var(--ui-radius, .25rem);
  background: transparent;
  color: var(--muted);
  font-size: .76rem;
}

.sub-toggle-btn:hover {
  background: var(--soft);
  color: var(--ink);
}

.sub-toggle-btn:active:not(:disabled) {
  background: var(--soft);
  opacity: .78;
}

.sub-toggle-btn svg {
  width: .85rem;
  height: .85rem;
}

.sub-action-btn {
  min-height: 2.5rem;
  font-size: .76rem;
}

.delete-btn {
  color: var(--error);
  opacity: .84;
}

.delete-btn:hover:not(:disabled),
.delete-btn:active:not(:disabled) {
  background: var(--soft);
  color: var(--error);
  opacity: 1;
}

.delete-confirm {
  display: inline-flex;
  align-items: center;
  gap: .35rem;
}

.delete-confirm-btn {
  color: var(--error);
  font-weight: 600;
}

.delete-confirm-btn:hover:not(:disabled),
.delete-confirm-btn:active:not(:disabled) {
  background: var(--soft);
  color: var(--error);
  opacity: .82;
}

.delete-cancel-btn {
  color: var(--muted);
}

.delete-cancel-btn:hover:not(:disabled),
.delete-cancel-btn:active:not(:disabled) {
  background: var(--soft);
  color: var(--ink);
}

@media (max-width: 600px) {
  .comment-item {
    grid-template-columns: 2rem minmax(0, 1fr);
    gap: .6rem;
  }

  .avatar-btn {
    width: 2rem;
    height: 2rem;
    min-height: 2rem;
  }

  .avatar-btn.is-sub {
    width: 1.625rem;
    height: 1.625rem;
    min-height: 1.625rem;
  }

  .sub-replies {
    margin-left: 0;
    padding-left: .65rem;
  }

  .action-btn,
  .sub-toggle-btn,
  .sub-action-btn {
    min-height: 2.75rem;
  }

  .reply-composer-actions {
    flex-wrap: wrap;
    gap: .4rem;
  }

  .reply-composer-actions :deep(button) {
    min-height: 2.75rem;
  }
}
</style>
