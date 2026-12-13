<script setup lang="ts">
import { computed } from 'vue'
import { BookmarkX, Clock, Film, MoreHorizontal } from '@lucide/vue'
import MediaCover from '@/components/media/MediaCover.vue'
import { UiButton, UiPopover, UiSkeleton, UiSpinner } from '@/components/ui'
import { useInfiniteScroll } from '@/composables/useInfiniteScroll'
import { usePullToRefresh } from '@/composables/usePullToRefresh'
import type { PgcFollowViewModel } from '@/pages/favorites/types'
import type { PgcFollowType } from '@/types/pgcFollow'

const props = defineProps<{
  model: PgcFollowViewModel
  refreshHandler: () => Promise<void> | void
}>()

const emit = defineEmits<{
  selectType: [followType: PgcFollowType]
  openSeason: [seasonId: number]
  unfollow: [seasonId: number]
  loadMore: []
  retry: []
  goDiscover: []
  goLogin: []
}>()

const pull = usePullToRefresh({
  onRefresh: () => props.refreshHandler(),
  enabled: () => props.model.loggedIn && !props.model.authExpired && props.model.status !== 'loading',
})

const infinite = useInfiniteScroll({
  hasMore: () => props.model.loggedIn && !props.model.authExpired && props.model.hasMore && !props.model.loadMoreError,
  loading: () => props.model.loadingMore || props.model.status === 'loading',
  refreshing: () => props.model.refreshing,
  onLoadMore: () => emit('loadMore'),
})

const showPullIndicator = computed(
  () =>
    pull.state.value === 'pulling'
    || pull.state.value === 'armed'
    || pull.state.value === 'refreshing'
    || props.model.refreshing,
)

const pullLabel = computed(() => {
  if (pull.state.value === 'refreshing' || props.model.refreshing) return '正在刷新'
  if (pull.state.value === 'armed') return '释放刷新'
  return '下拉刷新'
})

const pullFillStyle = computed(() => ({
  transform: `scaleX(${pull.progress.value})`,
}))

const unfollowLabel = computed(() => (props.model.followType === 2 ? '取消追剧' : '取消追番'))
const emptyHeading = computed(() => (props.model.followType === 2 ? '还没有追剧记录' : '还没有追番记录'))
const activeErrorBanner = computed(() => {
  if (props.model.actionError) return props.model.actionError
  if (props.model.errorMessage && props.model.items.length > 0) return props.model.errorMessage
  return null
})
</script>

<template>
  <section class="pgc-follow-page" aria-label="追番追剧">
    <div
      class="pull-indicator"
      :class="{ 'is-visible': showPullIndicator, 'is-armed': pull.state.value === 'armed' }"
      :aria-hidden="!showPullIndicator"
      role="status"
      aria-live="polite"
    >
      <UiSpinner v-if="pull.state.value === 'refreshing' || model.refreshing" class="pull-spinner" />
      <span v-else class="pull-track" aria-hidden="true">
        <span class="pull-fill" :style="pullFillStyle"></span>
      </span>
      <span class="pull-label">{{ pullLabel }}</span>
    </div>

    <div class="pgc-follow-content" :style="pull.contentStyle.value">
      <div
        v-if="!model.loggedIn || model.authExpired"
        class="login-gate"
        data-testid="pgc-follow-login-gate"
      >
        <Film class="gate-icon" aria-hidden="true" />
        <h2>未登录 B 站账号</h2>
        <p>
          {{
            model.authExpired
              ? '登录状态已失效，请重新登录 B 站账号'
              : '登录后同步查看你的追番与追剧清单及续看进度'
          }}
        </p>
        <UiButton class="primary login-cta" @click="emit('goLogin')">去登录</UiButton>
      </div>

      <template v-else>
        <header class="pgc-follow-toolbar" data-testid="pgc-follow-toolbar">
          <div class="follow-type-switch" role="tablist" aria-label="追番追剧分类">
            <button
              type="button"
              role="tab"
              class="follow-type-pill"
              :class="{ 'is-active': model.followType === 1 }"
              :aria-selected="model.followType === 1"
              data-testid="pgc-type-bangumi"
              @click="emit('selectType', 1)"
            >
              追番
            </button>
            <button
              type="button"
              role="tab"
              class="follow-type-pill"
              :class="{ 'is-active': model.followType === 2 }"
              :aria-selected="model.followType === 2"
              data-testid="pgc-type-cinema"
              @click="emit('selectType', 2)"
            >
              追剧
            </button>
          </div>
          <span
            v-if="model.status !== 'loading' || model.items.length > 0"
            class="follow-total"
            data-testid="pgc-follow-total"
          >
            共 {{ model.total }} 部
          </span>
        </header>

        <div
          v-if="activeErrorBanner"
          class="notice-banner is-error"
          data-testid="pgc-follow-error-banner"
          role="alert"
        >
          <span>{{ activeErrorBanner }}</span>
          <UiButton
            v-if="!model.actionError && model.errorMessage"
            class="text-button retry-inline"
            @click="emit('retry')"
          >
            重试
          </UiButton>
        </div>

        <p
          v-else-if="model.notice"
          class="notice-banner"
          data-testid="pgc-follow-notice"
          role="status"
          aria-live="polite"
        >
          {{ model.notice }}
        </p>

        <div
          v-if="model.status === 'loading' && !model.items.length"
          class="pgc-follow-grid"
          aria-busy="true"
          aria-label="正在加载追番追剧清单"
        >
          <article v-for="idx in 6" :key="idx" class="pgc-skeleton-card">
            <UiSkeleton class="pgc-skeleton-poster" radius="10px" />
            <div class="pgc-skeleton-body">
              <UiSkeleton width="78%" height="1rem" />
              <UiSkeleton width="52%" height="0.82rem" />
              <UiSkeleton width="62%" height="0.82rem" class="pgc-skeleton-bottom" />
            </div>
          </article>
        </div>

        <div
          v-else-if="model.status === 'error' && !model.items.length"
          class="empty-state"
          data-testid="pgc-follow-error"
          role="alert"
        >
          <Film class="gate-icon" aria-hidden="true" />
          <p>{{ model.errorMessage || '暂时无法加载清单，请稍后重试。' }}</p>
          <UiButton class="primary" @click="emit('retry')">重试</UiButton>
        </div>

        <div
          v-else-if="model.status === 'empty' || (model.status === 'ready' && !model.items.length)"
          class="empty-state"
          data-testid="pgc-follow-empty"
        >
          <Film class="gate-icon" aria-hidden="true" />
          <h2>{{ emptyHeading }}</h2>
          <p>可在搜索页「番剧 / 影视」或播放页一键加入</p>
          <UiButton class="discover-btn" data-testid="pgc-discover-btn" @click="emit('goDiscover')">
            去搜索发现
          </UiButton>
        </div>

        <template v-else-if="model.items.length">
          <div class="pgc-follow-grid" data-testid="pgc-follow-grid">
            <article
              v-for="item in model.items"
              :key="item.seasonId"
              class="pgc-follow-card"
              :class="{ 'is-removing': item.removing }"
              data-testid="pgc-follow-card"
              :data-season-id="item.seasonId"
              @click="emit('openSeason', item.seasonId)"
            >
              <div class="pgc-cover-frame">
                <MediaCover
                  class="pgc-cover"
                  :media-key="`ss${item.seasonId}`"
                  :src="item.coverUrl"
                  :alt="item.title"
                  lazy
                />
              </div>

              <div class="pgc-follow-body">
                <div class="pgc-follow-head">
                  <button
                    type="button"
                    class="pgc-follow-title-btn"
                    @click.stop="emit('openSeason', item.seasonId)"
                  >
                    {{ item.title }}
                  </button>
                  <div class="pgc-follow-menu-wrap" @click.stop>
                    <UiPopover label="更多操作" align="right">
                      <template #trigger>
                        <MoreHorizontal class="more-icon" aria-hidden="true" />
                      </template>
                      <button
                        type="button"
                        class="popover-danger-item"
                        data-testid="pgc-unfollow-btn"
                        @click="emit('unfollow', item.seasonId)"
                      >
                        <BookmarkX class="menu-item-icon" aria-hidden="true" />
                        <span>{{ unfollowLabel }}</span>
                      </button>
                    </UiPopover>
                  </div>
                </div>

                <p v-if="item.metaLabel" class="pgc-follow-meta">
                  {{ item.metaLabel }}
                </p>

                <p
                  class="pgc-follow-progress"
                  :class="{ 'is-unwatched': !item.hasProgress }"
                  data-testid="pgc-follow-progress"
                >
                  <Clock v-if="item.hasProgress" class="progress-icon" aria-hidden="true" />
                  <span>{{ item.progressLabel }}</span>
                </p>
              </div>
            </article>
          </div>

          <div
            v-if="model.hasMore || model.loadingMore || model.loadMoreError"
            :ref="infinite.setSentinel"
            class="infinite-footer"
            data-testid="pgc-follow-sentinel"
          >
            <div v-if="model.loadingMore" class="infinite-loading" role="status" aria-live="polite">
              <UiSpinner />
              <span>正在加载更多…</span>
            </div>
            <div v-else-if="model.loadMoreError" class="infinite-error" role="alert">
              <span>{{ model.loadMoreError }}</span>
              <UiButton class="text-button retry-inline" @click="emit('loadMore')">重试</UiButton>
            </div>
          </div>

          <p v-else-if="model.status === 'ready'" class="list-end-note">
            已显示全部 {{ model.total }} 部
          </p>
        </template>
      </template>
    </div>
  </section>
</template>

<style scoped>
.pgc-follow-page {
  position: relative;
  display: grid;
  align-content: start;
  min-width: 0;
}

.pull-indicator {
  display: flex;
  align-items: center;
  justify-content: center;
  gap: 0.5rem;
  height: 0;
  overflow: hidden;
  opacity: 0;
  color: var(--muted);
  font-size: var(--text-micro, 0.75rem);
  transition: height 160ms var(--motion-easing), opacity 160ms var(--motion-easing);
}

.pull-indicator.is-visible {
  height: 2.25rem;
  opacity: 1;
}

.pull-indicator.is-armed {
  color: var(--ink);
}

.pull-track {
  width: 2.5rem;
  height: 3px;
  border-radius: var(--radius-pill, 999px);
  background: var(--border-subtle);
  overflow: hidden;
}

.pull-fill {
  display: block;
  width: 100%;
  height: 100%;
  background: var(--ink);
  transform-origin: left center;
}

.pull-spinner {
  width: 0.9rem;
  height: 0.9rem;
}

.pgc-follow-content {
  display: grid;
  gap: 1rem;
  align-content: start;
  min-width: 0;
}

.pgc-follow-toolbar {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 0.75rem;
  min-height: 2.5rem;
  min-width: 0;
}

.follow-type-switch {
  display: inline-flex;
  align-items: center;
  gap: 0.15rem;
  padding: 3px;
  border-radius: var(--radius-pill, 999px);
  background: var(--surface-2);
  border: 1px solid var(--border-subtle);
}

.follow-type-pill {
  display: inline-flex;
  align-items: center;
  justify-content: center;
  min-height: 2rem;
  padding: 0 0.9rem;
  border: 1px solid transparent;
  border-radius: var(--radius-pill, 999px);
  background: transparent;
  color: var(--muted);
  font-size: var(--text-meta, 0.8125rem);
  font-weight: 500;
  line-height: 1.3;
  white-space: nowrap;
  cursor: pointer;
  transition:
    color var(--motion-duration) var(--motion-easing),
    background var(--motion-duration) var(--motion-easing),
    border-color var(--motion-duration) var(--motion-easing),
    box-shadow var(--motion-duration) var(--motion-easing);
}

.follow-type-pill:hover:not(.is-active) {
  color: var(--ink);
}

.follow-type-pill:focus-visible {
  outline: 2px solid var(--focus);
  outline-offset: 2px;
}

.follow-type-pill.is-active {
  background: var(--surface-1);
  border-color: var(--border-subtle);
  box-shadow: var(--shadow-sm);
  color: var(--ink);
  font-weight: 600;
}

:global(:root[data-appearance="dark"]) .follow-type-pill.is-active {
  background: var(--surface-3);
  border-color: var(--border-strong);
  box-shadow: none;
}

@media (prefers-color-scheme: dark) {
  :global(:root[data-appearance="system"]) .follow-type-pill.is-active {
    background: var(--surface-3);
    border-color: var(--border-strong);
    box-shadow: none;
  }
}

.follow-total {
  font-size: var(--text-meta, 0.8125rem);
  color: var(--muted);
  font-variant-numeric: tabular-nums;
  white-space: nowrap;
}

.notice-banner {
  margin: 0;
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 0.75rem;
  padding: 0.6rem 0.9rem;
  border-radius: var(--radius-sm, 8px);
  background: var(--surface-2);
  border: 1px solid var(--border-subtle);
  color: var(--ink-secondary);
  font-size: var(--text-meta, 0.8125rem);
}

.notice-banner.is-error {
  background: var(--danger-soft, rgba(220, 38, 38, 0.1));
  border-color: var(--danger-border, rgba(220, 38, 38, 0.24));
  color: var(--danger);
}

.retry-inline {
  min-height: 2rem;
  padding: 0 0.65rem;
  flex-shrink: 0;
}

.pgc-follow-grid {
  display: grid;
  grid-template-columns: repeat(auto-fill, minmax(21.5rem, 1fr));
  gap: 0.9rem;
  min-width: 0;
}

.pgc-follow-card,
.pgc-skeleton-card {
  display: grid;
  grid-template-columns: 5.25rem minmax(0, 1fr);
  align-items: stretch;
  gap: 0.9rem;
  padding: 0.85rem;
  border-radius: var(--radius-md, 12px);
  background: var(--surface-1);
  border: 1px solid var(--border-subtle);
  box-shadow: var(--shadow-sm);
  min-width: 0;
}

.pgc-follow-card {
  cursor: pointer;
  transition:
    background var(--motion-duration) var(--motion-easing),
    border-color var(--motion-duration) var(--motion-easing),
    opacity var(--motion-duration) var(--motion-easing);
}

.pgc-follow-card:hover {
  border-color: var(--border-strong);
  background: var(--surface-hover, var(--surface-1));
}

.pgc-follow-card:active {
  opacity: 0.92;
}

.pgc-follow-card.is-removing {
  opacity: 0.42;
  pointer-events: none;
}

.pgc-cover-frame {
  position: relative;
  width: 100%;
  aspect-ratio: 3 / 4;
  border-radius: 10px;
  overflow: hidden;
  background: var(--surface-2);
  box-shadow: inset 0 0 0 1px var(--border-inner);
  flex-shrink: 0;
}

.pgc-cover {
  display: block;
  width: 100%;
  height: 100%;
}

.pgc-follow-body {
  display: flex;
  flex-direction: column;
  min-width: 0;
  min-height: 100%;
  gap: 0.35rem;
}

.pgc-follow-head {
  display: grid;
  grid-template-columns: minmax(0, 1fr) auto;
  align-items: start;
  gap: 0.25rem;
}

.pgc-follow-title-btn {
  display: -webkit-box;
  -webkit-line-clamp: 2;
  -webkit-box-orient: vertical;
  overflow: hidden;
  padding: 0;
  border: 0;
  background: transparent;
  color: var(--ink);
  font: inherit;
  font-size: 0.92rem;
  font-weight: 600;
  line-height: 1.4;
  text-align: left;
  cursor: pointer;
  word-break: break-word;
}

.pgc-follow-title-btn:focus-visible {
  outline: 2px solid var(--focus);
  outline-offset: 2px;
  border-radius: 4px;
}

.pgc-follow-menu-wrap {
  margin: -0.25rem -0.25rem 0 0;
  flex-shrink: 0;
}

.pgc-follow-menu-wrap :deep(.ui-icon-button) {
  width: 2rem;
  height: 2rem;
  min-width: 2rem;
  min-height: 2rem;
  padding: 0;
  border-radius: 999px;
  display: inline-grid;
  place-items: center;
  color: var(--muted);
}

.pgc-follow-menu-wrap :deep(.ui-icon-button:hover) {
  color: var(--ink);
  background: var(--surface-2);
}

.more-icon {
  width: 1rem;
  height: 1rem;
}

.popover-danger-item {
  display: inline-flex;
  align-items: center;
  gap: 0.5rem;
  width: 100%;
  min-height: 2.25rem;
  padding: 0.4rem 0.65rem;
  border: 0;
  border-radius: var(--radius-sm, 8px);
  background: transparent;
  color: var(--ink);
  font-size: var(--text-meta, 0.8125rem);
  font-weight: 500;
  text-align: left;
  white-space: nowrap;
  cursor: pointer;
  transition: background var(--motion-duration) var(--motion-easing), color var(--motion-duration) var(--motion-easing);
}

.popover-danger-item:hover {
  background: var(--danger-soft, rgba(220, 38, 38, 0.1));
  color: var(--danger);
}

.menu-item-icon {
  width: 0.9375rem;
  height: 0.9375rem;
  flex-shrink: 0;
}

.pgc-follow-meta {
  margin: 0;
  font-size: 0.78125rem;
  line-height: 1.4;
  color: var(--muted);
  font-variant-numeric: tabular-nums;
  white-space: nowrap;
  overflow: hidden;
  text-overflow: ellipsis;
}

.pgc-follow-progress {
  margin: 0;
  margin-top: auto;
  padding-top: 0.35rem;
  display: inline-flex;
  align-items: center;
  gap: 0.35rem;
  font-size: 0.78rem;
  font-weight: 500;
  line-height: 1.35;
  color: var(--ink-secondary);
  font-variant-numeric: tabular-nums;
  min-width: 0;
}

.pgc-follow-progress span {
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.pgc-follow-progress.is-unwatched {
  color: var(--muted);
  font-weight: 400;
}

.progress-icon {
  width: 0.8125rem;
  height: 0.8125rem;
  flex-shrink: 0;
  color: var(--muted);
}

.pgc-skeleton-poster {
  width: 100%;
  aspect-ratio: 3 / 4;
}

.pgc-skeleton-body {
  display: flex;
  flex-direction: column;
  gap: 0.5rem;
  min-width: 0;
}

.pgc-skeleton-bottom {
  margin-top: auto;
}

.login-gate,
.empty-state {
  width: min(100%, 28rem);
  margin: 2rem auto;
  display: grid;
  justify-items: center;
  align-content: center;
  gap: 0.85rem;
  padding: 2.5rem 1.75rem;
  background: var(--surface-1);
  border: 1px solid var(--border-subtle);
  border-radius: var(--radius-lg, 16px);
  box-shadow: var(--shadow-sm);
  text-align: center;
}

.gate-icon {
  width: 2.15rem;
  height: 2.15rem;
  color: var(--muted);
}

.login-gate h2,
.empty-state h2 {
  margin: 0;
  font-size: var(--text-section, 0.9375rem);
  font-weight: 600;
  color: var(--ink);
}

.login-gate p,
.empty-state p {
  margin: 0;
  color: var(--muted);
  font-size: var(--text-meta, 0.8125rem);
  line-height: 1.55;
  max-width: 22rem;
}

.discover-btn {
  min-height: 2.25rem;
  padding: 0 1.1rem;
  border-radius: var(--radius-pill, 999px);
  background: var(--surface-2);
  border: 1px solid var(--border-subtle);
  color: var(--ink);
}

.discover-btn:hover {
  border-color: var(--border-strong);
}

.infinite-footer {
  display: flex;
  align-items: center;
  justify-content: center;
  min-height: 2.5rem;
  padding: 0.5rem 0;
}

.infinite-loading,
.infinite-error {
  display: inline-flex;
  align-items: center;
  gap: 0.5rem;
  font-size: var(--text-meta, 0.8125rem);
  color: var(--muted);
}

.infinite-error {
  color: var(--danger);
}

.list-end-note {
  margin: 0;
  padding: 0.35rem 0 0.75rem;
  text-align: center;
  font-size: var(--text-micro, 0.75rem);
  color: var(--muted);
  font-variant-numeric: tabular-nums;
}

@media (max-width: 680px) {
  .pgc-follow-grid {
    grid-template-columns: 1fr;
    gap: 0.75rem;
  }

  .follow-type-pill {
    min-height: 2.25rem;
  }
}

@media (max-width: 600px), (pointer: coarse) {
  .pgc-follow-menu-wrap :deep(.ui-icon-button) {
    width: 2.5rem;
    height: 2.5rem;
    min-width: 2.5rem;
    min-height: 2.5rem;
  }
}

@media (max-width: 420px) {
  .pgc-follow-card,
  .pgc-skeleton-card {
    grid-template-columns: 4.5rem minmax(0, 1fr);
    gap: 0.75rem;
    padding: 0.75rem;
  }

  .pgc-follow-title-btn {
    font-size: 0.875rem;
  }
}
</style>
