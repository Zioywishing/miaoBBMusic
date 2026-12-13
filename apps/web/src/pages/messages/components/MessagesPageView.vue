<script setup lang="ts">
import { ref } from 'vue'
import { Bell, RotateCcw } from '@lucide/vue'
import { UiButton, UiSkeleton, UiSpinner } from '@/components/ui'
import { useInfiniteScroll } from '@/composables/useInfiniteScroll'
import { usePullToRefresh } from '@/composables/usePullToRefresh'
import type { MessagesPageViewModel } from '@/pages/messages/hooks/useMessagesPage'
import type { MessageItem, MessageKind } from '@/types/messages'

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
}>()

const brokenImages = ref<Record<string, boolean>>({})

function markBroken(key: string) {
  brokenImages.value = { ...brokenImages.value, [key]: true }
}

const pull = usePullToRefresh({
  minRefreshMs: 220,
  enabled: () => props.model.loggedIn && !(props.model.status === 'loading' && props.model.items.length === 0),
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
          <div class="messages-tabs" role="tablist" aria-label="消息分类" data-no-pull-refresh>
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
          <article
            v-for="row in model.items"
            :key="`${row.kind}-${row.id}`"
            class="message-row"
            :class="{ 'is-clickable': row.clickable, 'is-system': row.kind === 'system' }"
            :tabindex="row.clickable ? 0 : undefined"
            :role="row.clickable ? 'button' : undefined"
            :data-testid="`message-row-${row.id}`"
            @click="row.clickable && emit('openMessage', row.raw)"
            @keydown.enter.prevent="row.clickable && emit('openMessage', row.raw)"
            @keydown.space.prevent="row.clickable && emit('openMessage', row.raw)"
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
                <p class="message-head">
                  <span class="actor-name">{{ row.actorName }}</span>
                  <span class="action-summary">{{ row.actionSummary }}</span>
                  <span v-if="row.timeLabel" class="message-time">· {{ row.timeLabel }}</span>
                </p>
                <p v-if="row.content" class="message-content">{{ row.content }}</p>
                <p v-if="row.sourceExcerpt" class="source-excerpt">{{ row.sourceExcerpt }}</p>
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
            </template>
          </article>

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
  </section>
</template>

<style scoped>
.messages-page { position: relative; min-width: 0; }
.guest-gate { display: grid; justify-items: center; align-content: center; gap: .85rem; min-height: 50vh; text-align: center; padding: 2rem 1rem; }
.guest-icon { width: 2rem; height: 2rem; color: var(--muted); }
.guest-gate p { color: var(--muted); font-size: .86rem; }

.pull-indicator { position: absolute; top: -2.25rem; left: 0; right: 0; height: 2rem; display: flex; align-items: center; justify-content: center; gap: .5rem; pointer-events: none; opacity: 0; transition: opacity var(--motion-duration) var(--motion-easing); }
.pull-indicator.is-visible { opacity: 1; }
.pull-track { display: block; width: 3rem; height: 1.5px; background: var(--line); overflow: hidden; }
.pull-fill { display: block; width: 100%; height: 100%; background: var(--ink); transform-origin: center; }
.pull-spinner { width: .875rem; height: .875rem; border-width: 1.5px; color: var(--muted); }
.pull-label { font-size: .72rem; color: var(--muted); }
.pull-indicator.is-armed .pull-label { color: var(--ink); }

.messages-shell {
  width: min(100%, 44rem);
  margin: 0 auto;
  display: grid;
  gap: .5rem;
  align-content: start;
  min-width: 0;
}

.messages-tabs-wrap {
  border-bottom: 1px solid var(--line);
  min-width: 0;
}

.messages-tabs {
  display: flex;
  align-items: center;
  gap: 1.5rem;
  min-width: 0;
  overflow-x: auto;
  scrollbar-width: none;
  white-space: nowrap;
}
.messages-tabs::-webkit-scrollbar { display: none; }

.messages-tab {
  position: relative;
  display: inline-flex;
  align-items: center;
  gap: .3rem;
  min-height: 2.5rem;
  padding: .45rem .05rem;
  border: 0;
  border-radius: 0;
  background: transparent;
  color: var(--muted);
  font-size: .88rem;
  font-weight: 450;
  white-space: nowrap;
  flex-shrink: 0;
  transition: color var(--motion-duration) var(--motion-easing), opacity var(--motion-duration) var(--motion-easing);
}
.messages-tab:hover { background: transparent; color: var(--ink); }
.messages-tab:active { background: transparent; opacity: .76; }
.messages-tab.is-active { color: var(--ink); font-weight: 600; }
.messages-tab::after {
  content: '';
  position: absolute;
  left: 0;
  right: 0;
  bottom: 0;
  height: 1.5px;
  background: var(--ink);
  transform: scaleX(0);
  transform-origin: center;
  transition: transform var(--motion-duration) var(--motion-easing);
}
.messages-tab.is-active::after { transform: scaleX(1); }

.tab-unread-dot {
  width: 4px;
  height: 4px;
  border-radius: 50%;
  background: var(--ink);
  flex-shrink: 0;
  align-self: flex-start;
  margin-top: .3rem;
}

.messages-skeletons { display: grid; }
.message-skeleton-row {
  display: grid;
  grid-template-columns: 2.25rem minmax(0, 1fr);
  gap: .75rem;
  padding: 1rem 0;
  border-bottom: 1px solid var(--line);
}
.skeleton-avatar :deep(.ui-skeleton-line) { border-radius: 50%; }
.skeleton-lines { display: grid; gap: .5rem; min-width: 0; }

.messages-error {
  display: grid;
  justify-items: center;
  gap: .75rem;
  padding: 2.5rem 1rem;
  color: var(--muted);
  font-size: .86rem;
  text-align: center;
}

.messages-list { display: grid; min-width: 0; }

.message-row {
  display: grid;
  grid-template-columns: auto minmax(0, 1fr) auto;
  align-items: start;
  gap: .75rem;
  padding: 1rem .35rem;
  border-bottom: 1px solid var(--line);
  transition: background var(--motion-duration) var(--motion-easing), opacity var(--motion-duration) var(--motion-easing);
}
.message-row.is-system { grid-template-columns: minmax(0, 1fr); }
.message-row.is-clickable { cursor: pointer; }
.message-row.is-clickable:hover { background: var(--soft); }
.message-row.is-clickable:active { opacity: .78; }

.actor-avatar {
  width: 2.25rem;
  height: 2.25rem;
  min-height: 2.25rem;
  padding: 0;
  border: 1px solid var(--line);
  border-radius: 50%;
  background: var(--soft);
  color: var(--muted);
  overflow: hidden;
  display: grid;
  place-items: center;
  flex-shrink: 0;
}
.actor-avatar img { display: block; width: 100%; height: 100%; object-fit: cover; }
.actor-initial { font-size: .8rem; font-weight: 600; color: var(--muted); }

.message-body { display: grid; gap: .35rem; min-width: 0; }
.message-head {
  display: flex;
  flex-wrap: wrap;
  align-items: baseline;
  gap: .3rem;
  font-size: .8rem;
  color: var(--muted);
  line-height: 1.4;
}
.actor-name,
.system-title { color: var(--ink); font-weight: 550; }
.system-title { font-size: .88rem; }
.action-summary { color: var(--muted); }
.message-time { color: var(--muted); font-size: .76rem; font-variant-numeric: tabular-nums; }

.message-content {
  font-size: .88rem;
  line-height: 1.55;
  color: var(--ink);
  overflow-wrap: anywhere;
  user-select: text;
  -webkit-user-select: text;
}

.source-excerpt {
  padding-left: .6rem;
  border-left: 1px solid var(--line);
  font-size: .78rem;
  line-height: 1.45;
  color: var(--muted);
  display: -webkit-box;
  -webkit-box-orient: vertical;
  -webkit-line-clamp: 2;
  overflow: hidden;
  overflow-wrap: anywhere;
}

.target-thumb {
  display: block;
  width: 4.5rem;
  height: 2.5rem;
  border-radius: .2rem;
  overflow: hidden;
  background: var(--soft);
  border: 1px solid var(--line);
  flex-shrink: 0;
}
.target-thumb img { display: block; width: 100%; height: 100%; object-fit: cover; }

.infinite-sentinel { height: 1px; width: 100%; pointer-events: none; }
.stream-loading { display: flex; align-items: center; justify-content: center; height: 2rem; padding: .5rem 0; }
.stream-spinner { width: .875rem; height: .875rem; border-width: 1.5px; color: var(--muted); opacity: .75; }
.stream-error { display: flex; align-items: center; justify-content: center; gap: .35rem; min-height: 2.75rem; font-size: .78rem; color: var(--muted); }
.retry-inline { min-height: 2.75rem; padding: 0 .35rem; border: 0; background: transparent; color: var(--ink); font-size: .78rem; text-decoration: underline; text-underline-offset: .25em; }
.retry-inline:hover { background: transparent; opacity: .78; }
.retry-inline:active { background: var(--soft); opacity: .72; }
.stream-end { text-align: center; padding: 1.25rem 0 .75rem; font-size: .74rem; color: var(--muted); }

@media (max-width: 600px) {
  .messages-tab { min-height: 2.75rem; }
  .actor-avatar { width: 2rem; height: 2rem; min-height: 2rem; }
}

@media (max-width: 400px) {
  .target-thumb { display: none; }
  .message-row { grid-template-columns: auto minmax(0, 1fr); }
}

@media (max-width: 360px) {
  .messages-tabs { gap: .85rem; }
  .messages-tab { font-size: .8rem; }
}

@media (prefers-reduced-motion: reduce) {
  .pull-indicator { position: static; height: auto; }
  .pull-indicator.is-visible { padding-bottom: .5rem; }
  .messages-tab::after { transition: none; }
}
</style>
