<script setup lang="ts">
import { computed } from 'vue'
import { X } from '@lucide/vue'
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
              <h2 class="group-heading">{{ group.label }}</h2>
              <div class="cloud-history-grid">
                <VideoTile
                  v-for="item in group.items"
                  :key="item.videoId"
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
                  <template #actions>
                    <UiButton
                      class="remove-history"
                      :loading="model.removingId === item.videoId"
                      :disabled="!!model.removingId"
                      :aria-label="`删除云端历史 ${item.title}`"
                      @click="emit('remove', item.videoId)"
                    >
                      <X v-if="model.removingId !== item.videoId" />
                    </UiButton>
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
.cloud-history-page { position: relative; display: grid; align-content: start; min-width: 0; }
.pull-indicator { position: absolute; top: 0; left: 0; right: 0; height: 2.5rem; display: flex; align-items: center; justify-content: center; gap: .5rem; pointer-events: none; opacity: 0; transition: opacity var(--motion-duration) var(--motion-easing); }
.pull-indicator.is-visible { opacity: 1; }
.pull-track { display: block; width: 3rem; height: 1.5px; background: var(--line); overflow: hidden; }
.pull-fill { display: block; width: 100%; height: 100%; background: var(--ink); transform-origin: center; }
.pull-spinner { width: .875rem; height: .875rem; border-width: 1.5px; color: var(--muted); }
.pull-label { font-size: .72rem; color: var(--muted); }
.pull-indicator.is-armed .pull-label { color: var(--ink); }
.cloud-history-content { display: grid; gap: 1.5rem; align-content: start; min-width: 0; }
.login-gate { display: grid; justify-items: center; gap: 1rem; padding: 3rem 1rem; }
.login-cta, .retry-btn { min-height: 2.5rem; padding: .45rem 1.25rem; }
.inline-banner { display: flex; align-items: center; justify-content: space-between; gap: 1rem; padding: .45rem 0; border-bottom: 1px solid var(--line); font-size: .8rem; color: var(--muted); }
.retry-inline { min-height: 2.5rem; padding: 0 .35rem; border: 0; background: transparent; color: var(--ink); font-size: .8rem; text-decoration: underline; text-underline-offset: .25em; }
.retry-inline:hover { background: transparent; opacity: .78; }
.retry-inline:active { background: var(--soft); opacity: .72; }
.history-groups { display: grid; gap: 2rem; }
.history-group { display: grid; gap: 1rem; }
.group-heading { font-size: .84rem; font-weight: 550; color: var(--muted); letter-spacing: .02em; }
.cloud-history-grid { display: grid; grid-template-columns: repeat(auto-fill, minmax(13.5rem, 1fr)); gap: 1.75rem 1.25rem; contain: layout style; }
.cloud-history-grid > :deep(.video-tile) { content-visibility: auto; contain-intrinsic-size: auto 16rem; }
.history-skeleton { display: grid; gap: .6rem; min-width: 0; align-content: start; }
.position-meta, .watched-time, .meta-dot { font-size: .72rem; color: var(--muted); font-variant-numeric: tabular-nums; }
.remove-history { width: 2.5rem; min-width: 2.5rem; min-height: 2.5rem; padding: .5rem; background: var(--surface); background: color-mix(in srgb, var(--surface) 90%, transparent); color: var(--ink); border: 0; opacity: 0; transition: opacity var(--motion-duration) var(--motion-easing), background var(--motion-duration) var(--motion-easing); }
.remove-history svg { width: 1rem; height: 1rem; }
:deep(.video-tile:hover) .remove-history, :deep(.video-tile:focus-within) .remove-history, .remove-history:focus-visible { opacity: 1; }
.remove-history:active:not(:disabled) { background: var(--soft); opacity: .78; }
.infinite-sentinel { height: 1px; width: 100%; pointer-events: none; }
.feed-loading { display: flex; align-items: center; justify-content: center; height: 2rem; padding: .5rem 0; }
.feed-spinner { width: .875rem; height: .875rem; border-width: 1.5px; color: var(--muted); opacity: .7; }
.feed-end { text-align: center; padding: 1.25rem 0 .5rem; font-size: .74rem; color: var(--muted); }
@media (hover: none), (pointer: coarse), (max-width: 600px) {
  .remove-history { opacity: .82; }
  .remove-history:hover, .remove-history:focus-visible, .remove-history:active { opacity: 1; }
}
@media (max-width: 600px) {
  .cloud-history-content { gap: 1.15rem; }
  .login-cta, .retry-btn, .retry-inline { min-height: 2.75rem; }
  .cloud-history-grid { grid-template-columns: 1fr; gap: 1.25rem; }
  .cloud-history-grid > :deep(.video-tile) { contain-intrinsic-size: auto 5.5rem; }
  .history-skeleton { grid-template-columns: 7.5rem minmax(0, 1fr); gap: .75rem; align-items: start; }
  .remove-history { width: 2.75rem; min-width: 2.75rem; min-height: 2.75rem; background: var(--surface); color: var(--ink); }
}
@media (prefers-reduced-motion: reduce) {
  .pull-indicator { position: static; height: auto; }
  .pull-indicator.is-visible { padding-bottom: .5rem; }
}
</style>
