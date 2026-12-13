<script setup lang="ts">
import { computed } from 'vue'
import VideoTile from '@/components/media/VideoTile.vue'
import { UiButton, UiSkeleton, UiSpinner } from '@/components/ui'
import { useInfiniteScroll } from '@/composables/useInfiniteScroll'
import { usePullToRefresh } from '@/composables/usePullToRefresh'
import type { CloudHistoryViewModel } from '@/pages/history/types'

const props = defineProps<{
  model: CloudHistoryViewModel
  refreshHandler: () => Promise<void> | void
  loadMoreHandler: () => Promise<void> | void
}>()

const emit = defineEmits<{
  openVideo: [videoId: string]
  remove: [videoId: string]
  retry: []
  goLogin: []
}>()

const pull = usePullToRefresh({
  onRefresh: () => props.refreshHandler(),
  enabled: () => props.model.loggedIn && !props.model.authExpired && props.model.status !== 'loading',
})

const infinite = useInfiniteScroll({
  hasMore: () => props.model.loggedIn && !props.model.authExpired && props.model.hasMore && !props.model.errorMessage,
  loading: () => props.model.loadingMore || props.model.status === 'loading',
  refreshing: () => pull.state.value === 'refreshing' || props.model.refreshing,
  onLoadMore: () => props.loadMoreHandler(),
})

const showPullIndicator = computed(
  () => pull.state.value === 'pulling' || pull.state.value === 'armed' || pull.state.value === 'refreshing' || props.model.refreshing,
)
const pullLabel = computed(() => {
  if (pull.state.value === 'refreshing' || props.model.refreshing) return '正在刷新'
  if (pull.state.value === 'armed') return '释放刷新'
  return '下拉刷新'
})
const pullFillStyle = computed(() => ({
  transform: `scaleX(${pull.progress.value})`,
}))
</script>

<template>
  <section class="cloud-history-page" aria-label="B 站云端历史">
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

    <div class="cloud-history-content" :style="pull.contentStyle.value">
      <div v-if="!model.loggedIn || model.authExpired" class="empty-state login-gate" data-testid="cloud-history-login-gate">
        <p>{{ model.authExpired ? '登录状态已失效，请重新登录 B 站账号' : '登录后同步查看 B 站云端观看历史' }}</p>
        <UiButton class="primary login-cta" @click="emit('goLogin')">去登录</UiButton>
      </div>

      <template v-else>
        <div v-if="model.status === 'loading' && !model.totalCount" class="cloud-history-grid" aria-busy="true" aria-label="正在加载云端观看历史">
          <article v-for="index in 6" :key="`cloud-skeleton-${index}`" class="history-skeleton">
            <UiSkeleton cover />
            <UiSkeleton :lines="2" />
          </article>
        </div>

        <div v-else-if="model.status === 'error' && !model.totalCount" class="empty-state" role="alert">
          <p>{{ model.errorMessage || '云端观看历史加载失败，请稍后重试。' }}</p>
          <UiButton class="primary retry-btn" @click="emit('retry')">重试</UiButton>
        </div>

        <div v-else-if="!model.totalCount" class="empty-state">
          <p>云端观看历史为空</p>
        </div>

        <template v-else>
          <div v-if="model.errorMessage && !model.loadingMore" class="inline-banner" role="alert">
            <span>{{ model.errorMessage }}</span>
            <UiButton class="text-button retry-inline" @click="emit('retry')">点击重试</UiButton>
          </div>

          <div class="history-groups">
            <section v-for="group in model.groups" :key="group.key" class="history-group" :aria-label="group.label">
              <h2 class="group-heading">
                <span>{{ group.label }}</span>
                <span class="group-count">{{ group.items.length }}</span>
              </h2>
              <div class="cloud-history-grid">
                <VideoTile
                  v-for="item in group.items"
                  :key="item.videoId"
                  :class="{ 'is-removing': model.removingId === item.videoId }"
                  :video="item"
                  :author-id="item.authorId"
                  :progress-percent="item.progressPercent"
                  menu-remove-label="删除云端历史"
                  @open="emit('openVideo', $event)"
                  @menu-remove="emit('remove', item.videoId)"
                >
                  <template #meta>
                    <span class="position-meta">{{ item.positionLabel }}</span>
                    <span v-if="item.watchedTimeLabel" class="meta-dot" aria-hidden="true">·</span>
                    <span v-if="item.watchedTimeLabel" class="watched-time">{{ item.watchedTimeLabel }}</span>
                  </template>
                </VideoTile>
              </div>
            </section>
          </div>

          <div :ref="infinite.setSentinel" class="infinite-sentinel" aria-hidden="true"></div>

          <div v-if="model.loadingMore" class="feed-loading" role="status" aria-label="正在加载更多云端历史">
            <UiSpinner class="feed-spinner" />
          </div>
          <div v-else-if="!model.hasMore" class="feed-end">已显示全部云端历史</div>
        </template>
      </template>
    </div>
  </section>
</template>

<style scoped>
.cloud-history-page {
  position: relative;
  display: grid;
  align-content: start;
  min-width: 0;
}

.pull-indicator {
  position: absolute;
  top: 0;
  left: 0;
  right: 0;
  height: 2.5rem;
  display: flex;
  align-items: center;
  justify-content: center;
  gap: 0.5rem;
  pointer-events: none;
  opacity: 0;
  transition: opacity var(--motion-duration) var(--motion-easing);
}

.pull-indicator.is-visible {
  opacity: 1;
}

.pull-track {
  display: block;
  width: 3rem;
  height: 2px;
  border-radius: var(--radius-pill, 999px);
  background: var(--border-strong);
  overflow: hidden;
}

.pull-fill {
  display: block;
  width: 100%;
  height: 100%;
  background: var(--ink);
  transform-origin: center;
}

.pull-spinner {
  width: 0.875rem;
  height: 0.875rem;
  border-width: 1.5px;
  color: var(--muted);
}

.pull-label {
  font-size: var(--text-micro, 0.75rem);
  color: var(--muted);
}

.pull-indicator.is-armed .pull-label {
  color: var(--ink);
}

.cloud-history-content {
  display: grid;
  gap: 1.35rem;
  align-content: start;
  min-width: 0;
}

.empty-state {
  display: grid;
  justify-items: center;
  gap: 0.85rem;
  padding: 3rem 1.25rem;
  background: var(--surface-1);
  border: 1px solid var(--border-subtle);
  border-radius: var(--radius-lg, 16px);
  box-shadow: var(--shadow-sm);
  text-align: center;
  color: var(--muted);
  font-size: var(--text-body, 0.875rem);
}

.login-gate {
  width: min(100%, 28rem);
  margin: 2rem auto;
  padding: 2.5rem 1.75rem;
}

.login-cta,
.retry-btn {
  min-height: var(--ui-control-height, 2.25rem);
  padding: 0.45rem 1.25rem;
}

.inline-banner {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 1rem;
  padding: 0.65rem 1rem;
  border-radius: var(--radius-md, 12px);
  background: var(--danger-soft);
  font-size: var(--text-meta, 0.8125rem);
  color: var(--danger);
}

.retry-inline {
  min-height: 2.25rem;
  padding: 0 0.75rem;
  font-size: var(--text-micro, 0.75rem);
}

.history-groups {
  display: grid;
  gap: 1.85rem;
}

.history-group {
  display: grid;
  gap: 0.9rem;
}

.group-heading {
  margin: 0;
  display: inline-flex;
  align-items: baseline;
  gap: 0.45rem;
  font-size: var(--text-meta, 0.8125rem);
  font-weight: 600;
  color: var(--muted);
  letter-spacing: 0.01em;
}

.group-count {
  font-size: var(--text-micro, 0.75rem);
  font-weight: 450;
  color: var(--ink-tertiary);
  font-variant-numeric: tabular-nums;
}

.cloud-history-grid {
  display: grid;
  grid-template-columns: repeat(auto-fill, minmax(13.5rem, 1fr));
  gap: 1.75rem 1.25rem;
  contain: layout style;
}

.cloud-history-grid > :deep(.video-tile) {
  content-visibility: auto;
  contain-intrinsic-size: auto 16rem;
}

.history-skeleton {
  display: grid;
  gap: 0.6rem;
  min-width: 0;
  align-content: start;
}

.position-meta,
.watched-time,
.meta-dot {
  font-size: var(--text-micro, 0.75rem);
  color: var(--muted);
  font-variant-numeric: tabular-nums;
}

.cloud-history-grid > :deep(.video-tile.is-removing) {
  opacity: 0.42;
  pointer-events: none;
}

.infinite-sentinel {
  height: 1px;
  width: 100%;
  pointer-events: none;
}

.feed-loading {
  display: flex;
  align-items: center;
  justify-content: center;
  height: 2rem;
  padding: 0.5rem 0;
}

.feed-spinner {
  width: 0.875rem;
  height: 0.875rem;
  border-width: 1.5px;
  color: var(--muted);
  opacity: 0.75;
}

.feed-end {
  text-align: center;
  padding: 1.25rem 0 0.5rem;
  font-size: var(--text-micro, 0.75rem);
  color: var(--muted);
}

@media (max-width: 600px) {
  .cloud-history-content {
    gap: 1rem;
  }
  .login-cta,
  .retry-btn,
  .retry-inline {
    min-height: 2.65rem;
  }
  .cloud-history-grid {
    grid-template-columns: 1fr;
    gap: 1.15rem;
  }
  .cloud-history-grid > :deep(.video-tile) {
    contain-intrinsic-size: auto 5.5rem;
  }
  .history-skeleton {
    grid-template-columns: 7.5rem minmax(0, 1fr);
    gap: 0.75rem;
    align-items: start;
  }
}

@media (prefers-reduced-motion: reduce) {
  .pull-indicator {
    position: static;
    height: auto;
  }
  .pull-indicator.is-visible {
    padding-bottom: 0.5rem;
  }
}
</style>
