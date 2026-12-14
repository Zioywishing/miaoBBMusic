<script setup lang="ts">
import { nextTick, onBeforeUnmount, onMounted, ref, watch, type ComponentPublicInstance } from 'vue'
import { Bell, Info, MessageSquare, RotateCcw, ThumbsUp, X } from '@lucide/vue'
import CommentSection from '@/components/comments/CommentSection.vue'
import { UiButton, UiDrawer, UiIconButton, UiSkeleton, UiSpinner } from '@/components/ui'
import { useInfiniteScroll } from '@/composables/useInfiniteScroll'
import { usePullToRefresh } from '@/composables/usePullToRefresh'
import type { MessageRowView, MessagesPageViewModel } from '@/pages/messages/types'
import type { MessageItem, MessageKind } from '@/types/messages'
import { scrollElementIntoClosestSurface } from '@/utils/scrollSurface'

const MESSAGE_TABS: ReadonlyArray<{ kind: MessageKind; label: string }> = [
  { kind: 'reply', label: '回复我的' },
  { kind: 'at', label: '@我的' },
  { kind: 'like', label: '收到的赞' },
  { kind: 'system', label: '系统通知' },
]

const props = defineProps<{
  model: MessagesPageViewModel
  refreshHandler?: () => Promise<void> | void
  loadMoreHandler?: () => Promise<void> | void
}>()

const emit = defineEmits<{
  selectTab: [kind: MessageKind]
  refresh: []
  loadMore: []
  retry: []
  openMessage: [item: MessageItem]
  openActor: [mid: string]
  goLogin: []
  closeDynamicDrawer: []
  dismissNotice: []
  toggleLike: [item: MessageItem]
  toggleQuickReply: [item: MessageItem]
  updateReplyDraft: [value: string]
  submitQuickReply: [item: MessageItem]
  cancelQuickReply: []
}>()

const brokenImages = ref<Record<string, boolean>>({})
const quickReplyInputs = new Map<number, HTMLInputElement>()
const replyTriggerButtons = new Map<number, HTMLButtonElement>()
const tabsRailRef = ref<HTMLElement | null>(null)
const tabsOverflowLeft = ref(false)
const tabsOverflowRight = ref(false)
let tabsResizeObserver: ResizeObserver | null = null

function updateTabsOverflow() {
  const el = tabsRailRef.value
  if (!el) {
    tabsOverflowLeft.value = false
    tabsOverflowRight.value = false
    return
  }
  const maxScroll = el.scrollWidth - el.clientWidth
  if (maxScroll <= 1) {
    tabsOverflowLeft.value = false
    tabsOverflowRight.value = false
    return
  }
  tabsOverflowLeft.value = el.scrollLeft > 1
  tabsOverflowRight.value = el.scrollLeft < maxScroll - 1
}

function syncActiveTabIntoView() {
  const rail = tabsRailRef.value
  if (!rail) return
  const activeBtn = rail.querySelector<HTMLElement>('.messages-tab.is-active')
  if (activeBtn && rail.scrollWidth - rail.clientWidth > 1) {
    scrollElementIntoClosestSurface(activeBtn, { inline: 'nearest' })
  }
  updateTabsOverflow()
}

function markBroken(key: string) {
  brokenImages.value = { ...brokenImages.value, [key]: true }
}

function setQuickReplyInputRef(rowId: number, el: Element | ComponentPublicInstance | null) {
  if (el instanceof HTMLInputElement) {
    quickReplyInputs.set(rowId, el)
  } else {
    quickReplyInputs.delete(rowId)
  }
}

function setReplyTriggerRef(rowId: number, el: Element | ComponentPublicInstance | null) {
  if (el instanceof HTMLButtonElement) {
    replyTriggerButtons.set(rowId, el)
  } else {
    replyTriggerButtons.delete(rowId)
  }
}

watch(
  () => props.model.activeReplyId,
  async (nextId) => {
    if (nextId === null) return
    await nextTick()
    const input = quickReplyInputs.get(nextId)
    if (!input) return
    input.focus({ preventScroll: true })
    const composerEl = input.closest<HTMLElement>('.message-quick-reply') ?? input
    scrollElementIntoClosestSurface(composerEl, { block: 'nearest', paddingBottom: 16 })
  },
)

watch(
  [tabsRailRef, () => props.model.loggedIn] as const,
  ([el]) => {
    tabsResizeObserver?.disconnect()
    if (el && typeof ResizeObserver !== 'undefined') {
      if (!tabsResizeObserver) {
        tabsResizeObserver = new ResizeObserver(() => {
          updateTabsOverflow()
        })
      }
      tabsResizeObserver.observe(el)
    }
    void nextTick(() => {
      updateTabsOverflow()
    })
  },
  { immediate: true },
)

watch(
  [() => props.model.activeTab, () => props.model.tabUnread.reply, () => props.model.tabUnread.at, () => props.model.tabUnread.like, () => props.model.tabUnread.system] as const,
  () => {
    void nextTick(() => {
      syncActiveTabIntoView()
    })
  },
)

onMounted(() => {
  void nextTick(() => {
    updateTabsOverflow()
  })
  if (typeof window !== 'undefined') {
    window.addEventListener('resize', updateTabsOverflow)
  }
})

onBeforeUnmount(() => {
  tabsResizeObserver?.disconnect()
  tabsResizeObserver = null
  if (typeof window !== 'undefined') {
    window.removeEventListener('resize', updateTabsOverflow)
  }
})

const pull = usePullToRefresh({
  minRefreshMs: 220,
  enabled: () =>
    props.model.loggedIn
    && !props.model.activeDynamicDrawer
    && !(props.model.status === 'loading' && props.model.items.length === 0),
  async onRefresh() {
    if (props.refreshHandler) {
      await props.refreshHandler()
    } else {
      emit('refresh')
    }
  },
})

const infinite = useInfiniteScroll({
  hasMore: () => props.model.loggedIn && props.model.hasMore && !props.model.loadMoreError,
  loading: () => props.model.loadingMore || props.model.status === 'loading',
  refreshing: () => props.model.refreshing || pull.state.value === 'refreshing',
  async onLoadMore() {
    if (props.loadMoreHandler) {
      await props.loadMoreHandler()
    } else {
      emit('loadMore')
    }
  },
})

function onSelectTab(kind: MessageKind) {
  infinite.resetAutoFills()
  emit('selectTab', kind)
}

function onRowKeydown(event: KeyboardEvent, row: MessageRowView) {
  if (!row.clickable || event.target !== event.currentTarget) return
  if (event.key === 'Enter' || event.key === ' ') {
    event.preventDefault()
    emit('openMessage', row.raw)
  }
}

function onReplyDraftInput(event: Event) {
  const target = event.target
  if (target instanceof HTMLInputElement) {
    emit('updateReplyDraft', target.value)
  }
}

function onCancelQuickReply(rowId: number, restoreFocus = false) {
  if (props.model.replySubmitting) return
  emit('cancelQuickReply')
  if (restoreFocus) {
    void nextTick(() => {
      replyTriggerButtons.get(rowId)?.focus({ preventScroll: true })
    })
  }
}

function onReplyKeydown(event: KeyboardEvent, item: MessageItem) {
  event.stopPropagation()
  if (event.isComposing || event.keyCode === 229) return
  if (event.key === 'Escape') {
    event.preventDefault()
    onCancelQuickReply(item.id, true)
    return
  }
  if (event.key === 'Enter') {
    event.preventDefault()
    if (props.model.replyDraft.trim() && !props.model.replySubmitting) {
      emit('submitQuickReply', item)
    }
  }
}

function emptyLabelFor(kind: MessageKind): string {
  if (kind === 'reply') return '暂无回复消息'
  if (kind === 'at') return '暂无 @ 我的消息'
  if (kind === 'like') return '暂无收到的赞'
  return '暂无系统通知'
}
</script>

<template>
  <section class="messages-page" aria-label="消息中心">
    <div v-if="!model.loggedIn" class="guest-gate" data-testid="messages-login-gate">
      <Bell class="guest-icon" aria-hidden="true" />
      <h1>消息中心</h1>
      <p>登录后查看 B 站回复、@ 与点赞通知</p>
      <UiButton class="primary" @click="emit('goLogin')">去登录</UiButton>
    </div>

    <template v-else>
      <div
        class="pull-indicator"
        :class="{ 'is-visible': pull.state.value !== 'idle', 'is-armed': pull.state.value === 'armed' }"
        role="status"
        aria-live="polite"
      >
        <template v-if="pull.state.value === 'refreshing'">
          <UiSpinner class="pull-spinner" />
          <span class="pull-label">{{ pull.indicatorText.value }}</span>
        </template>
        <template v-else-if="pull.state.value !== 'idle'">
          <span class="pull-track" aria-hidden="true">
            <span class="pull-fill" :style="{ transform: `scaleX(${pull.progress.value})` }" />
          </span>
          <span class="pull-label">{{ pull.indicatorText.value }}</span>
        </template>
      </div>

      <div class="messages-shell" :style="pull.contentStyle.value">
        <div class="messages-tabs-wrap">
          <div
            ref="tabsRailRef"
            class="messages-tabs"
            :class="{
              'is-overflow-left': tabsOverflowLeft,
              'is-overflow-right': tabsOverflowRight,
            }"
            role="tablist"
            aria-label="消息分类"
            data-scroll-surface="x"
            data-no-pull-refresh
            @scroll.passive="updateTabsOverflow"
          >
            <button
              v-for="tab in MESSAGE_TABS"
              :key="tab.kind"
              type="button"
              role="tab"
              class="messages-tab"
              :class="{ 'is-active': model.activeTab === tab.kind }"
              :aria-selected="model.activeTab === tab.kind"
              :data-testid="`messages-tab-${tab.kind}`"
              @click="onSelectTab(tab.kind)"
            >
              <span>{{ tab.label }}</span>
              <span
                v-if="model.tabUnread[tab.kind]"
                class="tab-unread-dot"
                aria-hidden="true"
              />
            </button>
          </div>
        </div>

        <div
          v-if="model.feedbackNotice"
          class="messages-feedback-notice"
          role="status"
          data-testid="messages-feedback-notice"
        >
          <span class="feedback-notice-copy">
            <Info class="feedback-notice-icon" aria-hidden="true" />
            <span>{{ model.feedbackNotice }}</span>
          </span>
          <UiIconButton
            class="feedback-close-btn"
            aria-label="关闭提示"
            @click="emit('dismissNotice')"
          >
            <X />
          </UiIconButton>
        </div>

        <div
          v-if="(model.status === 'loading' || model.status === 'idle') && model.items.length === 0"
          class="messages-skeletons"
          aria-busy="true"
          aria-label="正在加载消息"
        >
          <div v-for="i in 5" :key="i" class="message-skeleton-row">
            <UiSkeleton width="2.25rem" height="2.25rem" class="skeleton-avatar" />
            <div class="skeleton-lines">
              <UiSkeleton width="12rem" height=".9rem" />
              <UiSkeleton :lines="2" />
            </div>
          </div>
        </div>

        <div v-else-if="model.status === 'error' && model.items.length === 0" class="messages-error" role="alert">
          <p>{{ model.errorMessage || '消息加载失败，请重试' }}</p>
          <UiButton @click="emit('retry')">
            <RotateCcw aria-hidden="true" />
            <span>重试</span>
          </UiButton>
        </div>

        <div v-else-if="model.status === 'empty' && model.items.length === 0" class="empty-state">
          <p>{{ emptyLabelFor(model.activeTab) }}</p>
        </div>

        <div v-else class="messages-list" data-testid="messages-list">
          <div class="messages-card">
            <article
              v-for="row in model.items"
              :key="`${row.kind}-${row.id}`"
              class="message-row"
              :class="{ 'is-clickable': row.clickable, 'is-system': row.kind === 'system' }"
              :tabindex="row.clickable ? 0 : undefined"
              :role="row.clickable ? 'button' : undefined"
              :data-testid="`message-row-${row.id}`"
              @click="row.clickable && emit('openMessage', row.raw)"
              @keydown="onRowKeydown($event, row)"
            >
              <!-- System notification row (avatarless) -->
              <template v-if="row.kind === 'system'">
                <div class="message-body">
                  <div class="message-head">
                    <span class="system-title">{{ row.title || '系统通知' }}</span>
                    <span v-if="row.timeLabel" class="message-time">{{ row.timeLabel }}</span>
                  </div>
                  <p v-if="row.content" class="message-content">{{ row.content }}</p>
                </div>
              </template>

              <!-- Social message row (reply / at / like) -->
              <template v-else>
                <button
                  type="button"
                  class="actor-avatar"
                  :aria-label="row.actorMid ? `前往 ${row.actorName} 空间` : row.actorName"
                  :disabled="!row.actorMid"
                  @click.stop="row.actorMid && emit('openActor', row.actorMid)"
                >
                  <img
                    v-if="row.actorAvatarUrl && !brokenImages[`av-${row.id}`]"
                    :src="row.actorAvatarUrl"
                    alt=""
                    loading="lazy"
                    @error="markBroken(`av-${row.id}`)"
                  />
                  <span v-else class="actor-initial" aria-hidden="true">{{ row.actorInitial }}</span>
                </button>

                <div class="message-body">
                  <div class="message-head">
                    <div class="message-actor-line">
                      <span class="actor-name">{{ row.actorName }}</span>
                      <span class="action-summary">{{ row.actionSummary }}</span>
                    </div>
                    <span v-if="row.timeLabel" class="message-time">{{ row.timeLabel }}</span>
                  </div>
                  <p v-if="row.content" class="message-content">{{ row.content }}</p>
                  <p v-if="row.sourceExcerpt" class="source-excerpt">{{ row.sourceExcerpt }}</p>

                  <div
                    v-if="row.canInlineInteract"
                    class="message-inline-actions"
                    data-testid="message-inline-actions"
                    @click.stop
                    @pointerdown.stop
                  >
                    <button
                      type="button"
                      class="msg-action-btn"
                      :class="{ 'is-liked': row.liked }"
                      :disabled="row.likePending"
                      :aria-pressed="row.liked"
                      :aria-label="row.liked ? '取消点赞该评论' : '点赞该评论'"
                      data-testid="message-quick-like-btn"
                      @click.stop="emit('toggleLike', row.raw)"
                    >
                      <ThumbsUp :fill="row.liked ? 'currentColor' : 'none'" aria-hidden="true" />
                      <span>{{ row.liked ? '已赞' : '赞' }}</span>
                    </button>

                    <button
                      :ref="(el) => setReplyTriggerRef(row.id, el)"
                      type="button"
                      class="msg-action-btn"
                      :class="{ 'is-open': model.activeReplyId === row.id }"
                      :aria-expanded="model.activeReplyId === row.id"
                      aria-label="快捷回复"
                      data-testid="message-quick-reply-btn"
                      @click.stop="emit('toggleQuickReply', row.raw)"
                    >
                      <MessageSquare aria-hidden="true" />
                      <span>回复</span>
                    </button>

                    <span
                      v-if="row.replied"
                      class="msg-replied-note"
                      data-testid="message-replied-badge"
                    >
                      已回复
                    </span>
                  </div>
                </div>

                <span
                  v-if="row.targetCoverUrl && !brokenImages[`cov-${row.id}`]"
                  class="target-thumb"
                  aria-hidden="true"
                >
                  <img
                    :src="row.targetCoverUrl"
                    alt=""
                    loading="lazy"
                    @error="markBroken(`cov-${row.id}`)"
                  />
                </span>

                <div
                  v-if="row.canInlineInteract && model.activeReplyId === row.id"
                  class="message-quick-reply"
                  data-testid="message-quick-reply-box"
                  data-no-pull-refresh
                  @click.stop
                  @pointerdown.stop
                >
                  <div class="quick-reply-row">
                    <input
                      :ref="(el) => setQuickReplyInputRef(row.id, el)"
                      type="text"
                      class="quick-reply-input"
                      maxlength="1000"
                      :placeholder="`回复 @${row.actorName}…`"
                      :aria-label="`回复 ${row.actorName}`"
                      :disabled="model.replySubmitting"
                      :value="model.replyDraft"
                      data-testid="message-quick-reply-input"
                      @input="onReplyDraftInput"
                      @keydown="onReplyKeydown($event, row.raw)"
                    />
                    <UiButton
                      class="primary quick-reply-send"
                      :disabled="!model.replyDraft.trim() || model.replySubmitting"
                      :loading="model.replySubmitting"
                      data-testid="message-quick-reply-send"
                      @click.stop="emit('submitQuickReply', row.raw)"
                    >
                      发送
                    </UiButton>
                    <button
                      type="button"
                      class="quick-reply-cancel"
                      :disabled="model.replySubmitting"
                      aria-label="取消回复"
                      data-testid="message-quick-reply-cancel"
                      @click.stop="onCancelQuickReply(row.id, false)"
                    >
                      <X class="cancel-icon" aria-hidden="true" />
                      <span class="cancel-label">取消</span>
                    </button>
                  </div>
                  <p
                    v-if="model.replyError"
                    class="quick-reply-error"
                    role="alert"
                    data-testid="message-quick-reply-error"
                  >
                    {{ model.replyError }}
                  </p>
                </div>
              </template>
            </article>
          </div>

          <div :ref="infinite.setSentinel" class="infinite-sentinel" aria-hidden="true" />

          <div v-if="model.loadingMore" class="stream-loading" role="status" aria-label="正在加载更多消息">
            <UiSpinner class="stream-spinner" />
          </div>
          <div v-else-if="model.loadMoreError" class="stream-error" role="alert">
            <span>{{ model.loadMoreError }}</span>
            <button type="button" class="retry-inline" @click="emit('loadMore')">点击重试</button>
          </div>
          <p v-else-if="!model.hasMore" class="stream-end">已浏览全部消息</p>
        </div>
      </div>
    </template>

    <UiDrawer
      v-if="model.activeDynamicDrawer"
      class="messages-dynamic-drawer"
      :title="model.activeDynamicDrawer.title"
      data-testid="messages-dynamic-drawer"
      @close="emit('closeDynamicDrawer')"
    >
      <CommentSection
        :video-id="`dynamic:${model.activeDynamicDrawer.oidStr}`"
        :oid-str="model.activeDynamicDrawer.oidStr"
        :reply-type="model.activeDynamicDrawer.replyType"
        :focus-rpid="model.activeDynamicDrawer.rpid"
        :focus-root-rpid="model.activeDynamicDrawer.rootRpid"
        hide-heading
        force-show
        @open-video="emit('closeDynamicDrawer')"
        @navigate-away="emit('closeDynamicDrawer')"
      />
    </UiDrawer>
  </section>
</template>

<style scoped>
.messages-page { position: relative; min-width: 0; }
.guest-gate { display: grid; justify-items: center; align-content: center; gap: .85rem; min-height: 50vh; text-align: center; padding: 2rem 1rem; }
.guest-icon { width: 2rem; height: 2rem; color: var(--muted); }
.guest-gate p { color: var(--muted); font-size: .86rem; }

.pull-indicator { position: absolute; top: -2.25rem; left: 0; right: 0; height: 2rem; display: flex; align-items: center; justify-content: center; gap: .5rem; pointer-events: none; opacity: 0; transition: opacity var(--motion-duration) var(--motion-easing); }
.pull-indicator.is-visible { opacity: 1; }
.pull-track { display: block; width: 3rem; height: 2px; border-radius: var(--radius-pill, 999px); background: var(--border-subtle, var(--line)); overflow: hidden; }
.pull-fill { display: block; width: 100%; height: 100%; background: var(--ink); transform-origin: center; }
.pull-spinner { width: .875rem; height: .875rem; border-width: 1.5px; color: var(--muted); }
.pull-label { font-size: .72rem; color: var(--muted); }
.pull-indicator.is-armed .pull-label { color: var(--ink); }

.messages-shell {
  width: min(100%, 48rem);
  margin: 0 auto;
  display: grid;
  grid-template-columns: minmax(0, 1fr);
  gap: 1rem;
  align-content: start;
  min-width: 0;
}

.messages-feedback-notice {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 0.625rem;
  min-width: 0;
  padding: 0.55rem 0.65rem 0.55rem 0.8rem;
  border-radius: var(--radius-sm, 10px);
  border: 1px solid var(--border-subtle, var(--line));
  background: var(--surface-2, var(--soft));
  color: var(--muted);
  font-size: var(--text-meta, 0.8125rem);
  line-height: 1.45;
}

.feedback-notice-copy {
  display: inline-flex;
  align-items: center;
  gap: 0.45rem;
  min-width: 0;
}

.feedback-notice-icon {
  width: 0.9375rem;
  height: 0.9375rem;
  flex-shrink: 0;
  color: var(--ink-tertiary, var(--muted));
}

.feedback-close-btn {
  flex-shrink: 0;
  width: 1.75rem;
  height: 1.75rem;
  min-width: 1.75rem;
  min-height: 1.75rem;
  padding: 0;
  color: var(--muted);
}

.feedback-close-btn :deep(svg) {
  width: 0.9375rem;
  height: 0.9375rem;
}

.messages-dynamic-drawer :deep(header h2) {
  min-width: 0;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.messages-tabs-wrap {
  display: flex;
  width: 100%;
  min-width: 0;
  max-width: 100%;
}

.messages-tabs {
  display: inline-flex;
  align-items: center;
  gap: .2rem;
  max-width: 100%;
  min-width: 0;
  padding: .25rem;
  border-radius: var(--radius-pill, 999px);
  background: var(--surface-2, var(--soft));
  border: 1px solid var(--border-subtle, var(--line));
  overflow-x: auto;
  overflow-y: clip;
  scrollbar-width: none;
  white-space: nowrap;
}
.messages-tabs::-webkit-scrollbar { display: none; }
.messages-tabs.is-overflow-right {
  -webkit-mask-image: linear-gradient(to right, #000 0, #000 calc(100% - 1.5rem), transparent 100%);
  mask-image: linear-gradient(to right, #000 0, #000 calc(100% - 1.5rem), transparent 100%);
}
.messages-tabs.is-overflow-left {
  -webkit-mask-image: linear-gradient(to right, transparent 0, #000 1.5rem, #000 100%);
  mask-image: linear-gradient(to right, transparent 0, #000 1.5rem, #000 100%);
}
.messages-tabs.is-overflow-left.is-overflow-right {
  -webkit-mask-image: linear-gradient(to right, transparent 0, #000 1.25rem, #000 calc(100% - 1.25rem), transparent 100%);
  mask-image: linear-gradient(to right, transparent 0, #000 1.25rem, #000 calc(100% - 1.25rem), transparent 100%);
}

.messages-tab {
  position: relative;
  display: inline-flex;
  align-items: center;
  justify-content: center;
  gap: .35rem;
  min-height: 2.125rem;
  padding: 0 .875rem;
  border: 0;
  border-radius: var(--radius-pill, 999px);
  background: transparent;
  color: var(--muted);
  font-size: .84rem;
  font-weight: 500;
  white-space: nowrap;
  flex-shrink: 0;
  transition:
    color var(--motion-duration) var(--motion-easing),
    background var(--motion-duration) var(--motion-easing),
    box-shadow var(--motion-duration) var(--motion-easing),
    opacity var(--motion-duration) var(--motion-easing);
}
.messages-tab:hover { background: var(--surface-hover, var(--soft)); color: var(--ink); }
.messages-tab:active { opacity: .78; }
.messages-tab.is-active {
  background: var(--surface-1, var(--surface));
  color: var(--ink);
  font-weight: 600;
  box-shadow: var(--shadow-sm);
}

:root[data-appearance="dark"] .messages-tabs {
  background: var(--surface-1, #16171C);
}
:root[data-appearance="dark"] .messages-tab.is-active {
  background: var(--surface-2, #1F2128);
  box-shadow: inset 0 0 0 1px var(--border-subtle);
}
@media (prefers-color-scheme: dark) {
  :root[data-appearance="system"] .messages-tabs {
    background: var(--surface-1, #16171C);
  }
  :root[data-appearance="system"] .messages-tab.is-active {
    background: var(--surface-2, #1F2128);
    box-shadow: inset 0 0 0 1px var(--border-subtle);
  }
}

.tab-unread-dot {
  width: 6px;
  height: 6px;
  border-radius: 50%;
  background: var(--live, var(--danger, var(--ink)));
  flex-shrink: 0;
}

.messages-skeletons {
  display: grid;
  grid-template-columns: minmax(0, 1fr);
  min-width: 0;
  border-radius: var(--radius-lg, 1rem);
  background: var(--surface-1, var(--surface));
  border: 1px solid var(--border-subtle, var(--line));
  box-shadow: var(--shadow-sm);
  overflow: hidden;
}
.message-skeleton-row {
  display: grid;
  grid-template-columns: 2.25rem minmax(0, 1fr);
  gap: .8rem;
  padding: 1rem 1.15rem;
}
.message-skeleton-row + .message-skeleton-row {
  border-top: 1px solid var(--border-subtle, var(--line));
}
.skeleton-avatar :deep(.ui-skeleton-line) { border-radius: 50%; }
.skeleton-lines { display: grid; gap: .5rem; min-width: 0; }

.messages-error,
.empty-state {
  display: grid;
  justify-items: center;
  align-content: center;
  gap: .85rem;
  min-height: 14rem;
  padding: 2.5rem 1rem;
  color: var(--muted);
  font-size: .86rem;
  text-align: center;
}

.messages-list { display: grid; grid-template-columns: minmax(0, 1fr); min-width: 0; }

.messages-card {
  display: grid;
  grid-template-columns: minmax(0, 1fr);
  border-radius: var(--radius-lg, 1rem);
  background: var(--surface-1, var(--surface));
  border: 1px solid var(--border-subtle, var(--line));
  box-shadow: var(--shadow-sm);
  overflow: hidden;
  min-width: 0;
}

.message-row {
  display: grid;
  grid-template-columns: auto minmax(0, 1fr) auto;
  align-items: start;
  gap: .8rem;
  padding: 1rem 1.15rem;
  min-width: 0;
  transition: background var(--motion-duration) var(--motion-easing), opacity var(--motion-duration) var(--motion-easing);
}
.message-row + .message-row {
  border-top: 1px solid var(--border-subtle, var(--line));
}
.message-row.is-system { grid-template-columns: minmax(0, 1fr); }
.message-row.is-clickable { cursor: pointer; }
.message-row.is-clickable:hover { background: var(--surface-hover, var(--soft)); }
.message-row.is-clickable:active:not(:has(.message-inline-actions:active, .message-quick-reply:active, .actor-avatar:active)) {
  opacity: .82;
}

.actor-avatar {
  width: 2.375rem;
  height: 2.375rem;
  min-height: 2.375rem;
  padding: 0;
  border: 1px solid var(--border-subtle, var(--line));
  border-radius: 50%;
  background: var(--surface-2, var(--soft));
  color: var(--muted);
  overflow: hidden;
  display: grid;
  place-items: center;
  flex-shrink: 0;
}
.actor-avatar img { display: block; width: 100%; height: 100%; object-fit: cover; }
.actor-initial { font-size: .82rem; font-weight: 600; color: var(--muted); }

.message-body { display: grid; grid-template-columns: minmax(0, 1fr); gap: .4rem; min-width: 0; }
.message-head {
  display: flex;
  align-items: baseline;
  justify-content: space-between;
  gap: .5rem;
  min-width: 0;
  font-size: .82rem;
  color: var(--muted);
  line-height: 1.45;
}
.message-actor-line {
  display: flex;
  flex-wrap: wrap;
  align-items: baseline;
  gap: .15rem .35rem;
  min-width: 0;
  flex: 1 1 auto;
}
.actor-name,
.system-title { color: var(--ink); font-weight: 600; }
.system-title { font-size: .88rem; min-width: 0; flex: 1 1 auto; }
.action-summary { color: var(--muted); }
.message-time {
  flex-shrink: 0;
  white-space: nowrap;
  color: var(--muted-2, var(--muted));
  font-size: .74rem;
  font-variant-numeric: tabular-nums;
}

.message-content {
  font-size: .88rem;
  line-height: 1.55;
  color: var(--ink);
  overflow-wrap: anywhere;
  user-select: text;
  -webkit-user-select: text;
}

.source-excerpt {
  padding: .45rem .7rem;
  border-radius: var(--radius-sm, .5rem);
  background: var(--surface-2, var(--soft));
  border-left: 2px solid var(--border-strong, var(--line));
  font-size: .78rem;
  line-height: 1.45;
  color: var(--muted);
  display: -webkit-box;
  -webkit-box-orient: vertical;
  -webkit-line-clamp: 2;
  overflow: hidden;
  overflow-wrap: anywhere;
}

.message-inline-actions {
  display: flex;
  align-items: center;
  gap: 0.75rem;
  margin-top: 0.15rem;
  min-width: 0;
}

.msg-action-btn {
  display: inline-flex;
  align-items: center;
  gap: 0.3rem;
  min-height: 1.75rem;
  padding: 0.15rem 0.35rem;
  margin-left: -0.35rem;
  border: 0;
  border-radius: var(--radius-xs, 6px);
  background: transparent;
  color: var(--muted);
  font: inherit;
  font-size: var(--text-micro, 0.75rem);
  font-weight: 500;
  white-space: nowrap;
  cursor: pointer;
  transition:
    color var(--motion-duration) var(--motion-easing),
    background var(--motion-duration) var(--motion-easing),
    opacity var(--motion-duration) var(--motion-easing);
}

.msg-action-btn + .msg-action-btn {
  margin-left: 0;
}

.msg-action-btn svg {
  width: 0.85rem;
  height: 0.85rem;
  flex-shrink: 0;
}

.msg-action-btn:hover:not(:disabled) {
  color: var(--ink);
  background: var(--surface-2, var(--soft));
}

.msg-action-btn.is-liked {
  color: var(--accent-ink);
}

.msg-action-btn.is-open {
  color: var(--ink);
  background: var(--surface-2, var(--soft));
  font-weight: 600;
}

.msg-action-btn:disabled {
  opacity: 0.55;
  cursor: default;
}

.msg-replied-note {
  font-size: 0.72rem;
  color: var(--muted-2, var(--muted));
  white-space: nowrap;
}

.message-quick-reply {
  grid-column: 2 / -1;
  display: grid;
  grid-template-columns: minmax(0, 1fr);
  gap: 0.4rem;
  margin-top: 0.25rem;
  padding-top: 0.55rem;
  border-top: 1px solid var(--border-subtle, var(--line));
  min-width: 0;
  cursor: default;
}

.quick-reply-row {
  display: grid;
  grid-template-columns: minmax(0, 1fr) auto auto;
  align-items: center;
  gap: 0.45rem;
  min-width: 0;
}

.quick-reply-input {
  width: 100%;
  min-width: 0;
  min-height: 2.375rem;
  padding: 0 0.75rem;
  border: 1px solid var(--border-subtle, var(--line));
  border-radius: var(--radius-sm, 10px);
  background: var(--surface-2, var(--soft));
  color: var(--ink);
  font: inherit;
  font-size: var(--text-meta, 0.8125rem);
  line-height: 1.4;
  transition: border-color var(--motion-duration) var(--motion-easing);
}

.quick-reply-input:focus {
  outline: none;
  border-color: var(--border-strong, var(--line));
  box-shadow: 0 0 0 2px var(--focus-ring, rgba(255, 255, 255, 0.08));
}

.quick-reply-input::placeholder {
  color: var(--ink-tertiary, var(--muted));
}

.quick-reply-send {
  min-height: 2.375rem;
  padding: 0 0.9rem;
  font-size: var(--text-meta, 0.8125rem);
  white-space: nowrap;
}

.quick-reply-cancel {
  display: inline-flex;
  align-items: center;
  justify-content: center;
  min-height: 2.375rem;
  padding: 0 0.65rem;
  border: 0;
  border-radius: var(--radius-pill, 999px);
  background: transparent;
  color: var(--muted);
  font: inherit;
  font-size: var(--text-meta, 0.8125rem);
  white-space: nowrap;
  cursor: pointer;
}

.quick-reply-cancel:hover:not(:disabled) {
  background: var(--surface-2, var(--soft));
  color: var(--ink);
}

.quick-reply-cancel:disabled {
  opacity: 0.55;
  cursor: default;
}

.quick-reply-cancel .cancel-icon {
  display: none;
  width: 0.95rem;
  height: 0.95rem;
}

.quick-reply-error {
  margin: 0;
  padding: 0.4rem 0.65rem;
  border-radius: var(--radius-xs, 8px);
  background: var(--danger-soft);
  color: var(--danger);
  font-size: var(--text-micro, 0.75rem);
  line-height: 1.45;
  overflow-wrap: anywhere;
}

.target-thumb {
  display: block;
  width: 4.5rem;
  height: 2.625rem;
  border-radius: var(--radius-sm, .5rem);
  overflow: hidden;
  background: var(--surface-2, var(--soft));
  box-shadow: inset 0 0 0 1px var(--border-inner, var(--line));
  flex-shrink: 0;
}
.target-thumb img { display: block; width: 100%; height: 100%; object-fit: cover; }

.infinite-sentinel { height: 1px; width: 100%; pointer-events: none; }
.stream-loading { display: flex; align-items: center; justify-content: center; height: 2rem; padding: .5rem 0; }
.stream-spinner { width: .875rem; height: .875rem; border-width: 1.5px; color: var(--muted); opacity: .75; }
.stream-error { display: flex; align-items: center; justify-content: center; gap: .5rem; min-height: 2.75rem; font-size: .8rem; color: var(--muted); }
.retry-inline {
  min-height: 2.25rem;
  padding: 0 .75rem;
  border: 1px solid var(--border-subtle, var(--line));
  border-radius: var(--radius-pill, 999px);
  background: var(--surface-1, transparent);
  color: var(--ink);
  font-size: .78rem;
  font-weight: 500;
}
.retry-inline:hover { background: var(--surface-2, var(--soft)); border-color: var(--border-strong, var(--line)); }
.retry-inline:active { opacity: .78; }
.stream-end { text-align: center; padding: 1.25rem 0 .75rem; font-size: .75rem; color: var(--muted-2, var(--muted)); }

@media (max-width: 750px) {
  .guest-gate h1 {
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
}

@media (max-width: 600px), (pointer: coarse) {
  .message-inline-actions {
    gap: 0.5rem;
    margin-top: 0.15rem;
    margin-bottom: -0.15rem;
  }
  .msg-action-btn {
    position: relative;
    min-height: 2.25rem;
    padding: 0 0.55rem;
    margin-left: -0.55rem;
    border-radius: var(--radius-pill, 999px);
  }
  .msg-action-btn::after {
    content: '';
    position: absolute;
    inset: -0.25rem 0;
  }
  .msg-action-btn + .msg-action-btn {
    margin-left: 0;
  }
}

@media (max-width: 600px) {
  .messages-tab { min-height: 2.75rem; padding: 0 .75rem; }
  .messages-card,
  .messages-skeletons { border-radius: var(--radius-md, .75rem); }
  .message-row,
  .message-skeleton-row { padding: .9rem .95rem; gap: .7rem; }
  .actor-avatar { width: 2.125rem; height: 2.125rem; min-height: 2.125rem; }
  .retry-inline { min-height: 2.75rem; }
  .message-quick-reply {
    grid-column: 1 / -1;
  }
  .quick-reply-row {
    gap: 0.375rem;
  }
  .quick-reply-input {
    height: 2.5rem;
    min-height: 2.5rem;
    padding: 0 0.7rem;
    border-radius: var(--radius-sm, 10px);
  }
  .quick-reply-send {
    height: 2.5rem;
    min-height: 2.5rem;
    padding: 0 0.875rem;
    border-radius: var(--radius-sm, 10px);
  }
  .quick-reply-cancel {
    width: 2.5rem;
    min-width: 2.5rem;
    height: 2.5rem;
    min-height: 2.5rem;
    padding: 0;
    border-radius: var(--radius-sm, 10px);
  }
  .quick-reply-cancel .cancel-label {
    display: none;
  }
  .quick-reply-cancel .cancel-icon {
    display: block;
  }
}

@media (max-width: 420px) {
  .messages-tabs {
    display: grid;
    grid-template-columns: repeat(4, minmax(0, 1fr));
    width: 100%;
    padding: 3px;
    gap: 2px;
    overflow-x: visible;
  }
  .messages-tab {
    width: 100%;
    min-width: 0;
    padding: 0 .25rem;
    font-size: .75rem;
    min-height: 2.5rem;
    justify-content: center;
    gap: .25rem;
  }
}

@media (max-width: 400px) {
  .target-thumb { display: none; }
  .message-row { grid-template-columns: auto minmax(0, 1fr); padding: .85rem .85rem; }
}

@media (max-width: 380px) {
  .messages-tabs {
    display: flex;
    align-items: center;
    width: 100%;
    max-width: 100%;
    padding: .25rem;
    gap: .2rem;
    overflow-x: auto;
    overflow-y: clip;
    overscroll-behavior-x: contain;
    scroll-padding-inline: .75rem;
  }
  .messages-tab {
    flex: 0 0 auto;
    width: auto;
    min-width: auto;
    padding: 0 .75rem;
    font-size: .8rem;
    min-height: 2.5rem;
    gap: .35rem;
  }
}

@media (max-width: 360px) {
  .quick-reply-row {
    gap: 0.3rem;
  }
  .quick-reply-send {
    padding: 0 0.725rem;
    font-size: 0.78rem;
  }
  .quick-reply-cancel {
    width: 2.5rem;
    min-width: 2.5rem;
    height: 2.5rem;
    min-height: 2.5rem;
  }
}

@media (prefers-reduced-motion: reduce) {
  .pull-indicator { position: static; height: auto; }
  .pull-indicator.is-visible { padding-bottom: .5rem; }
}
</style>
