<script setup lang="ts">
import { computed, nextTick, ref, watch, type ComponentPublicInstance } from 'vue'
import { CheckCheck, ListPlus, MoreHorizontal, Play, Trash2, X } from '@lucide/vue'
import VideoTile from '@/components/media/VideoTile.vue'
import { UiButton, UiDialog, UiPopover, UiSkeleton, UiSpinner } from '@/components/ui'
import { usePullToRefresh } from '@/composables/usePullToRefresh'
import type { WatchLaterViewModel } from '@/pages/favorites/types'

type WatchLaterModelProp = WatchLaterViewModel & {
  clearingAll?: boolean
  clearAllDialogOpen?: boolean
  clearAllError?: string
}

const props = defineProps<{
  model: WatchLaterModelProp
  refreshHandler: () => Promise<void> | void
}>()

const emit = defineEmits<{
  openVideo: [videoId: string]
  remove: [videoId: string]
  playAll: []
  enqueueAll: []
  clearViewed: []
  openClearAll: []
  closeClearAll: []
  confirmClearAll: []
  retry: []
  goLogin: []
}>()

const cancelClearAllBtnRef = ref<ComponentPublicInstance | HTMLElement | null>(null)

watch(
  () => props.model.clearAllDialogOpen,
  (isOpen) => {
    if (!isOpen) return
    void nextTick(() => {
      const raw = cancelClearAllBtnRef.value
      const btn = raw instanceof HTMLElement ? raw : (raw?.$el as HTMLElement | undefined)
      btn?.focus({ preventScroll: true })
    })
  },
  { immediate: true },
)

const pull = usePullToRefresh({
  onRefresh: () => props.refreshHandler(),
  enabled: () => props.model.loggedIn && !props.model.authExpired && props.model.status !== 'loading',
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
  <section class="watch-later-page" aria-label="稍后再看">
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

    <div class="watch-later-content" :style="pull.contentStyle.value">
      <div v-if="!model.loggedIn || model.authExpired" class="empty-state login-gate" data-testid="watch-later-login-gate">
        <p>{{ model.authExpired ? '登录状态已失效，请重新登录 B 站账号' : '登录后管理 B 站稍后再看' }}</p>
        <UiButton class="primary login-cta" @click="emit('goLogin')">去登录</UiButton>
      </div>

      <template v-else>
        <p v-if="model.notice" class="notice" role="status">{{ model.notice }}</p>

        <div v-if="model.errorMessage && model.videos.length" class="inline-banner" role="alert">
          <span>{{ model.errorMessage }}</span>
          <UiButton class="text-button retry-inline" @click="emit('retry')">重试</UiButton>
        </div>

        <header v-if="model.videos.length || model.status === 'ready'" class="wl-toolbar" data-testid="watch-later-toolbar">
          <span class="wl-count">共 {{ model.total }} 个视频</span>
          <div class="wl-actions">
            <div class="wl-actions-primary">
              <UiButton
                class="primary play-all-btn"
                :disabled="model.validCount === 0"
                @click="emit('playAll')"
              >
                <Play aria-hidden="true" />
                <span>播放全部</span>
              </UiButton>
              <UiButton
                class="text-button ghost-action"
                :disabled="model.validCount === 0"
                @click="emit('enqueueAll')"
              >
                <ListPlus aria-hidden="true" />
                <span>加入队列</span>
              </UiButton>
            </div>
            <UiPopover
              v-if="model.total > 0"
              class="wl-more-popover"
              label="稍后再看更多操作"
              align="right"
              data-testid="watch-later-more-popover"
            >
              <template #trigger>
                <MoreHorizontal aria-hidden="true" />
              </template>
              <UiButton
                class="popover-menu-item"
                data-testid="watch-later-clear-viewed-btn"
                :disabled="model.watchedCount === 0 || model.clearingViewed || Boolean(model.clearingAll)"
                :loading="model.clearingViewed"
                @click="emit('clearViewed')"
              >
                <CheckCheck v-if="!model.clearingViewed" aria-hidden="true" />
                <span>清除已看完</span>
              </UiButton>
              <hr class="popover-divider" />
              <UiButton
                class="popover-menu-item is-danger"
                data-testid="watch-later-clear-all-btn"
                :disabled="model.total === 0 || Boolean(model.clearingAll) || model.clearingViewed"
                @click="emit('openClearAll')"
              >
                <Trash2 aria-hidden="true" />
                <span>清空稍后再看</span>
              </UiButton>
            </UiPopover>
          </div>
        </header>

        <div v-if="model.status === 'loading' && !model.videos.length" class="wl-grid" aria-busy="true" aria-label="正在加载稍后再看">
          <div v-for="slot in 8" :key="slot" class="wl-skeleton">
            <UiSkeleton cover />
            <UiSkeleton :lines="2" />
          </div>
        </div>

        <div v-else-if="model.status === 'error' && !model.videos.length" class="empty-state" role="alert">
          <p>{{ model.errorMessage || '稍后再看加载失败，请稍后重试。' }}</p>
          <UiButton class="retry-btn" @click="emit('retry')">重试</UiButton>
        </div>

        <div v-else-if="model.videos.length" class="wl-grid">
          <template v-for="video in model.videos" :key="video.videoId">
            <article
              v-if="video.invalid"
              class="invalid-tile"
              :class="{ 'is-removing': model.removingId === video.videoId }"
              data-testid="invalid-watch-later-video"
            >
              <div class="invalid-cover" aria-hidden="true">
                <span class="invalid-label">已失效</span>
              </div>
              <div class="invalid-caption">
                <div class="invalid-caption-head">
                  <strong class="invalid-title">{{ video.title || '已失效视频' }}</strong>
                  <UiButton
                    class="invalid-remove-btn"
                    :loading="model.removingId === video.videoId"
                    :disabled="!!model.removingId || model.clearingViewed"
                    :aria-label="`移出稍后再看 ${video.title}`"
                    @click="emit('remove', video.videoId)"
                  >
                    <X v-if="model.removingId !== video.videoId" />
                  </UiButton>
                </div>
                <span class="invalid-author">{{ video.authorName || '视频已失效' }}</span>
              </div>
            </article>

            <VideoTile
              v-else
              :class="{ 'is-watched': video.watched, 'is-removing': model.removingId === video.videoId }"
              :video="video"
              :author-id="video.authorId"
              :play-count-label="video.statusLabel ? '' : video.playCountLabel"
              :meta-label="video.statusLabel"
              :progress-percent="video.progressPercent"
              menu-remove-label="移出稍后再看"
              @open="emit('openVideo', $event)"
              @menu-remove="emit('remove', video.videoId)"
            />
          </template>
        </div>

        <div v-else class="empty-state">
          <p>稍后再看列表为空</p>
          <p class="empty-hint">可在任意视频卡片「⋯」或播放页一键加入</p>
        </div>
      </template>
    </div>

    <Transition name="dialog-motion">
      <UiDialog
        v-if="model.clearAllDialogOpen"
        title="清空稍后再看"
        data-testid="watch-later-clear-all-dialog"
        @close="emit('closeClearAll')"
      >
        <div class="clear-all-confirm">
          <p class="clear-all-copy">
            确定清空全部 {{ model.total }} 个稍后再看视频吗？此操作将同步清空 B 站云端列表且不可撤销。
          </p>
          <p
            v-if="model.clearAllError"
            class="message error"
            role="alert"
            data-testid="watch-later-clear-all-error"
          >
            {{ model.clearAllError }}
          </p>
          <div class="dialog-actions">
            <UiButton
              ref="cancelClearAllBtnRef"
              autofocus
              data-testid="watch-later-clear-all-cancel"
              :disabled="Boolean(model.clearingAll)"
              @click="emit('closeClearAll')"
            >
              取消
            </UiButton>
            <UiButton
              class="danger confirm-clear-all-btn"
              data-testid="watch-later-clear-all-confirm"
              :loading="Boolean(model.clearingAll)"
              @click="emit('confirmClearAll')"
            >
              确认清空
            </UiButton>
          </div>
        </div>
      </UiDialog>
    </Transition>
  </section>
</template>

<style scoped>
.watch-later-page {
  position: relative;
  display: grid;
  grid-template-columns: minmax(0, 1fr);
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

.watch-later-content {
  display: grid;
  grid-template-columns: minmax(0, 1fr);
  gap: 1.25rem;
  align-content: start;
  min-width: 0;
}

.notice {
  margin: 0;
  padding: 0.65rem 1rem;
  border-radius: var(--radius-md, 12px);
  background: var(--surface-1);
  border: 1px solid var(--border-subtle);
  box-shadow: var(--shadow-sm);
  font-size: var(--text-meta, 0.8125rem);
  color: var(--ink);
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

.empty-state {
  display: grid;
  justify-items: center;
  gap: 0.75rem;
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

.empty-hint {
  margin: 0;
  font-size: var(--text-micro, 0.75rem);
  color: var(--muted);
}

.wl-toolbar {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  justify-content: space-between;
  gap: 0.65rem 1rem;
  padding: 0.65rem 1rem;
  background: var(--surface-1);
  border: 1px solid var(--border-subtle);
  border-radius: var(--radius-lg, 16px);
  box-shadow: var(--shadow-sm);
}

.wl-count {
  font-size: var(--text-meta, 0.8125rem);
  font-weight: 500;
  color: var(--muted);
  font-variant-numeric: tabular-nums;
}

.wl-actions {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: 0.4rem;
  min-width: 0;
}

.wl-actions-primary {
  display: inline-flex;
  align-items: center;
  gap: 0.4rem;
  min-width: 0;
}

.play-all-btn {
  min-height: var(--ui-control-height, 2.25rem);
  font-size: var(--text-meta, 0.8125rem);
  padding: 0.35rem 0.95rem;
  white-space: nowrap;
}

.ghost-action {
  min-height: var(--ui-control-height, 2.25rem);
  font-size: var(--text-meta, 0.8125rem);
  padding: 0.35rem 0.75rem;
  color: var(--ink-secondary);
  white-space: nowrap;
}

.play-all-btn svg,
.ghost-action svg {
  width: 0.9rem;
  height: 0.9rem;
  flex-shrink: 0;
}

.wl-more-popover :deep(.ui-icon-button) {
  width: var(--ui-control-height, 2.25rem);
  min-width: var(--ui-control-height, 2.25rem);
  height: var(--ui-control-height, 2.25rem);
  min-height: var(--ui-control-height, 2.25rem);
  padding: 0;
  border-radius: var(--radius-pill, 999px);
  border: 1px solid var(--border-subtle);
  background: var(--surface-2);
  color: var(--ink-secondary);
}

.popover-menu-item {
  gap: 0.55rem;
  font-size: var(--text-meta, 0.8125rem);
  font-weight: 500;
  white-space: nowrap;
}

.popover-menu-item svg {
  width: 0.92rem;
  height: 0.92rem;
  flex-shrink: 0;
}

.wl-more-popover :deep(.popover-menu-item.is-danger) {
  color: var(--danger);
}

.wl-more-popover :deep(.popover-menu-item.is-danger:hover:not(:disabled)) {
  background: var(--danger-soft);
  color: var(--danger);
}

.popover-divider {
  margin: 0.25rem 0.35rem;
  border: 0;
  border-top: 1px solid var(--border-subtle);
}

.clear-all-confirm {
  display: grid;
  grid-template-columns: minmax(0, 1fr);
  gap: 0.9rem;
  min-width: 0;
}

.clear-all-copy {
  margin: 0;
  font-size: var(--text-body, 0.875rem);
  line-height: 1.6;
  color: var(--ink-secondary);
}

.message.error {
  margin: 0;
  padding: 0.5rem 0.75rem;
  border-radius: var(--radius-xs, 8px);
  background: var(--danger-soft);
  color: var(--danger);
  font-size: var(--text-meta, 0.8125rem);
  line-height: 1.45;
}

.dialog-actions {
  display: flex;
  justify-content: flex-end;
  gap: 0.625rem;
  margin-top: 0.25rem;
}

.confirm-clear-all-btn {
  border: 1px solid color-mix(in srgb, var(--danger) 28%, transparent);
}

.wl-grid {
  display: grid;
  grid-template-columns: repeat(auto-fill, minmax(13.5rem, 1fr));
  gap: 1.35rem 1rem;
  contain: style;
}

.wl-grid > :deep(.video-tile) {
  content-visibility: auto;
  contain-intrinsic-size: auto 16rem;
  overflow-clip-margin: 6px;
}

.wl-skeleton {
  display: grid;
  gap: 0.6rem;
  min-width: 0;
  align-content: start;
}

:deep(.video-tile.is-watched .cover) {
  opacity: 0.72;
  transition: opacity var(--motion-duration) var(--motion-easing);
}

:deep(.video-tile.is-watched:hover .cover) {
  opacity: 1;
}

:deep(.video-tile.is-removing),
.invalid-tile.is-removing {
  opacity: 0.42;
  pointer-events: none;
}

.invalid-tile {
  display: flex;
  flex-direction: column;
  gap: 0.6rem;
  min-width: 0;
  color: var(--muted);
  transition: opacity var(--motion-duration) var(--motion-easing);
}

.invalid-cover {
  aspect-ratio: 16 / 9;
  border-radius: var(--radius-md, 12px);
  background: var(--surface-2);
  box-shadow: inset 0 0 0 1px var(--border-inner);
  display: grid;
  place-items: center;
}

.invalid-label {
  padding: 0.2rem 0.65rem;
  border-radius: var(--radius-pill, 999px);
  background: var(--surface-1);
  border: 1px solid var(--border-subtle);
  font-size: var(--text-micro, 0.75rem);
  font-weight: 500;
  color: var(--muted);
}

.invalid-caption {
  display: grid;
  gap: 0.25rem;
  min-width: 0;
}

.invalid-caption-head {
  display: grid;
  grid-template-columns: minmax(0, 1fr) auto;
  align-items: start;
  gap: 0.15rem;
  min-width: 0;
}

.invalid-title {
  font-size: var(--text-body, 0.875rem);
  font-weight: 500;
  line-height: 1.45;
  color: var(--muted);
  display: -webkit-box;
  -webkit-line-clamp: 2;
  -webkit-box-orient: vertical;
  overflow: hidden;
}

.invalid-remove-btn {
  width: 2.25rem;
  min-width: 2.25rem;
  min-height: 2.25rem;
  margin: -0.2rem 0 0;
  padding: 0;
  border: 0;
  background: transparent;
  color: var(--muted);
  flex-shrink: 0;
}

.invalid-remove-btn:hover:not(:disabled) {
  background: var(--surface-2);
  color: var(--ink);
}

.invalid-remove-btn svg {
  width: 0.95rem;
  height: 0.95rem;
}

.invalid-author {
  font-size: var(--text-micro, 0.75rem);
  color: var(--muted);
}

@media (max-width: 600px) {
  .watch-later-content {
    gap: 1rem;
  }
  .wl-toolbar {
    padding: 0.65rem 0.8rem;
  }
  .wl-actions {
    width: 100%;
    justify-content: space-between;
  }
  .wl-more-popover :deep(.ui-icon-button) {
    width: 2.65rem;
    min-width: 2.65rem;
    height: 2.65rem;
    min-height: 2.65rem;
  }
  .play-all-btn,
  .ghost-action,
  .retry-inline,
  .login-cta,
  .retry-btn {
    min-height: 2.65rem;
  }
  .wl-grid {
    grid-template-columns: 1fr;
    gap: 1.15rem;
  }
  .wl-grid > :deep(.video-tile) {
    contain-intrinsic-size: auto 5.5rem;
  }
  .wl-skeleton,
  .invalid-tile {
    display: grid;
    grid-template-columns: 7.5rem minmax(0, 1fr);
    gap: 0.75rem;
    align-items: start;
  }
  .invalid-cover {
    border-radius: 8px;
  }
  .invalid-remove-btn {
    width: 2.65rem;
    min-width: 2.65rem;
    min-height: 2.65rem;
  }
}

@media (max-width: 360px) {
  .invalid-tile {
    grid-template-columns: 6.5rem minmax(0, 1fr);
    gap: 0.6rem;
  }
  .wl-actions {
    flex-wrap: nowrap;
    gap: 0.3rem;
  }
  .wl-actions-primary {
    gap: 0.3rem;
  }
  .play-all-btn {
    padding: 0 0.65rem;
    font-size: 0.75rem;
    min-height: 2.375rem;
  }
  .ghost-action {
    padding: 0 0.5rem;
    font-size: 0.75rem;
    min-height: 2.375rem;
  }
  .wl-more-popover :deep(.ui-icon-button) {
    width: 2.375rem;
    min-width: 2.375rem;
    height: 2.375rem;
    min-height: 2.375rem;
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
