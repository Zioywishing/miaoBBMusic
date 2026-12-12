<script setup lang="ts">
import { computed } from 'vue'
import { CheckCheck, ListPlus, Play, X } from '@lucide/vue'
import VideoTile from '@/components/media/VideoTile.vue'
import { UiButton, UiSkeleton, UiSpinner } from '@/components/ui'
import { usePullToRefresh } from '@/composables/usePullToRefresh'
import type { WatchLaterViewModel } from '@/pages/favorites/types'

const props = defineProps<{
  model: WatchLaterViewModel
  refreshHandler: () => Promise<void> | void
}>()

const emit = defineEmits<{
  openVideo: [videoId: string]
  remove: [videoId: string]
  playAll: []
  enqueueAll: []
  clearViewed: []
  retry: []
  goLogin: []
}>()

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
            <UiButton
              class="primary play-all-btn"
              :disabled="model.validCount === 0"
              @click="emit('playAll')"
            >
              <Play />
              <span>播放全部</span>
            </UiButton>
            <UiButton
              class="text-button ghost-action"
              :disabled="model.validCount === 0"
              @click="emit('enqueueAll')"
            >
              <ListPlus />
              <span>加入队列</span>
            </UiButton>
            <UiButton
              class="text-button ghost-action"
              :disabled="model.watchedCount === 0 || model.clearingViewed"
              :loading="model.clearingViewed"
              @click="emit('clearViewed')"
            >
              <CheckCheck v-if="!model.clearingViewed" />
              <span>清除已看完</span>
            </UiButton>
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
          <UiButton class="primary retry-btn" @click="emit('retry')">重试</UiButton>
        </div>

        <div v-else-if="model.videos.length" class="wl-grid">
          <template v-for="video in model.videos" :key="video.videoId">
            <article
              v-if="video.invalid"
              class="invalid-tile"
              data-testid="invalid-watch-later-video"
            >
              <div class="invalid-cover" aria-hidden="true">
                <span class="invalid-label">已失效</span>
              </div>
              <div class="invalid-caption">
                <strong class="invalid-title">{{ video.title || '已失效视频' }}</strong>
                <span class="invalid-author">{{ video.authorName || '视频已失效' }}</span>
              </div>
              <div class="invalid-actions">
                <UiButton
                  class="remove-video is-visible"
                  :loading="model.removingId === video.videoId"
                  :disabled="!!model.removingId || model.clearingViewed"
                  :aria-label="`移出稍后再看 ${video.title}`"
                  @click="emit('remove', video.videoId)"
                >
                  <X v-if="model.removingId !== video.videoId" />
                </UiButton>
              </div>
            </article>

            <VideoTile
              v-else
              :class="{ 'is-watched': video.watched }"
              :video="video"
              :author-id="video.authorId"
              :play-count-label="video.statusLabel ? '' : video.playCountLabel"
              :meta-label="video.statusLabel"
              :progress-percent="video.progressPercent"
              menu-remove-label="移出稍后再看"
              @open="emit('openVideo', $event)"
              @menu-remove="emit('remove', video.videoId)"
            >
              <template #actions>
                <UiButton
                  class="remove-video"
                  :loading="model.removingId === video.videoId"
                  :disabled="!!model.removingId || model.clearingViewed"
                  :aria-label="`移出稍后再看 ${video.title}`"
                  @click="emit('remove', video.videoId)"
                >
                  <X v-if="model.removingId !== video.videoId" />
                </UiButton>
              </template>
            </VideoTile>
          </template>
        </div>

        <div v-else class="empty-state">
          <p>稍后再看列表为空</p>
          <p class="empty-hint">可在任意视频卡片「⋯」或播放页一键加入</p>
        </div>
      </template>
    </div>
  </section>
</template>

<style scoped>
.watch-later-page { position: relative; display: grid; align-content: start; min-width: 0; }
.pull-indicator { position: absolute; top: 0; left: 0; right: 0; height: 2.5rem; display: flex; align-items: center; justify-content: center; gap: .5rem; pointer-events: none; opacity: 0; transition: opacity var(--motion-duration) var(--motion-easing); }
.pull-indicator.is-visible { opacity: 1; }
.pull-track { display: block; width: 3rem; height: 1.5px; background: var(--line); overflow: hidden; }
.pull-fill { display: block; width: 100%; height: 100%; background: var(--ink); transform-origin: center; }
.pull-spinner { width: .875rem; height: .875rem; border-width: 1.5px; color: var(--muted); }
.pull-label { font-size: .72rem; color: var(--muted); }
.pull-indicator.is-armed .pull-label { color: var(--ink); }
.watch-later-content { display: grid; gap: 1.5rem; align-content: start; min-width: 0; }
.notice { margin: 0; padding: .45rem 0; border-bottom: 1px solid var(--line); font-size: .8rem; color: var(--ink); }
.inline-banner { display: flex; align-items: center; justify-content: space-between; gap: 1rem; padding: .45rem 0; border-bottom: 1px solid var(--line); font-size: .8rem; color: var(--muted); }
.retry-inline { min-height: 2.5rem; padding: 0 .35rem; border: 0; background: transparent; color: var(--ink); font-size: .8rem; text-decoration: underline; text-underline-offset: .25em; }
.retry-inline:hover { background: transparent; opacity: .78; }
.retry-inline:active { background: var(--soft); opacity: .72; }
.login-gate { display: grid; justify-items: center; gap: 1rem; padding: 3rem 1rem; }
.login-cta, .retry-btn { min-height: 2.5rem; padding: .45rem 1.25rem; }
.empty-hint { font-size: .78rem; color: var(--muted); margin-top: .35rem; }

.wl-toolbar {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  justify-content: space-between;
  gap: .65rem 1rem;
  padding-bottom: .8rem;
  border-bottom: 1px solid var(--line);
}

.wl-count {
  font-size: .8rem;
  color: var(--muted);
  font-variant-numeric: tabular-nums;
}

.wl-actions {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: .35rem .5rem;
  min-width: 0;
}

.play-all-btn {
  min-height: 2.5rem;
  font-size: .8rem;
  padding: .35rem .85rem;
}

.ghost-action {
  min-height: 2.5rem;
  font-size: .8rem;
  padding: .35rem .55rem;
  border: 0;
  background: transparent;
  color: var(--muted);
  transition: color var(--motion-duration) var(--motion-easing), background var(--motion-duration) var(--motion-easing), opacity var(--motion-duration) var(--motion-easing);
}

.ghost-action:hover:not(:disabled) {
  color: var(--ink);
  background: var(--soft);
}

.ghost-action:active:not(:disabled) {
  color: var(--ink);
  background: var(--soft);
  opacity: .78;
}

.ghost-action:disabled {
  opacity: .4;
}

.play-all-btn svg,
.ghost-action svg {
  width: .92rem;
  height: .92rem;
}

.wl-grid {
  display: grid;
  grid-template-columns: repeat(auto-fill, minmax(15.25rem, 1fr));
  gap: 2rem 1.25rem;
  contain: layout style;
}

.wl-grid > :deep(.video-tile) {
  content-visibility: auto;
  contain-intrinsic-size: auto 16rem;
  overflow-clip-margin: 6px;
}

.wl-skeleton {
  display: grid;
  gap: .6rem;
  min-width: 0;
  align-content: start;
}

:deep(.video-tile.is-watched .cover) {
  opacity: .72;
  transition: opacity var(--motion-duration) var(--motion-easing);
}

:deep(.video-tile.is-watched:hover .cover) {
  opacity: 1;
}

.remove-video {
  width: 2.5rem;
  min-width: 2.5rem;
  min-height: 2.5rem;
  padding: .5rem;
  background: var(--surface);
  background: color-mix(in srgb, var(--surface) 90%, transparent);
  color: var(--ink);
  border: 0;
  opacity: 0;
  transition: opacity var(--motion-duration) var(--motion-easing), background var(--motion-duration) var(--motion-easing);
}

.remove-video.is-visible,
:deep(.video-tile:hover) .remove-video,
:deep(.video-tile:focus-within) .remove-video,
.remove-video:focus-visible {
  opacity: 1;
}

.remove-video:active:not(:disabled) {
  background: var(--soft);
  opacity: .78;
}

.remove-video svg {
  width: 1rem;
  height: 1rem;
}

.invalid-tile {
  position: relative;
  display: flex;
  flex-direction: column;
  gap: .6rem;
  min-width: 0;
  color: var(--muted);
}

.invalid-cover {
  aspect-ratio: 16 / 9;
  border-radius: var(--ui-radius, .25rem);
  background: var(--soft);
  display: grid;
  place-items: center;
}

.invalid-label {
  font-size: .78rem;
  color: var(--muted);
  letter-spacing: .04em;
}

.invalid-caption {
  display: grid;
  gap: .25rem;
  min-width: 0;
}

.invalid-title {
  font-size: .88rem;
  font-weight: 500;
  color: var(--muted);
  display: -webkit-box;
  -webkit-line-clamp: 2;
  -webkit-box-orient: vertical;
  overflow: hidden;
}

.invalid-author {
  font-size: .75rem;
  color: var(--muted);
}

.invalid-actions {
  position: absolute;
  top: .35rem;
  right: .35rem;
}

@media (hover: none), (pointer: coarse), (max-width: 600px) {
  .remove-video {
    opacity: .82;
  }

  .remove-video:hover,
  .remove-video:focus-visible,
  .remove-video:active {
    opacity: 1;
  }
}

@media (max-width: 600px) {
  .watch-later-content { gap: 1.15rem; }
  .wl-toolbar { gap: .55rem .75rem; padding-bottom: .75rem; }
  .wl-actions { width: 100%; }
  .play-all-btn,
  .ghost-action,
  .retry-inline,
  .login-cta,
  .retry-btn { min-height: 2.75rem; }

  .wl-grid {
    grid-template-columns: 1fr;
    gap: 1.25rem;
  }

  .wl-grid > :deep(.video-tile) {
    contain-intrinsic-size: auto 5.5rem;
  }

  .wl-skeleton {
    grid-template-columns: 7.5rem minmax(0, 1fr);
    gap: .75rem;
    align-items: start;
  }

  .invalid-tile {
    display: grid;
    grid-template-columns: 7.5rem minmax(0, 1fr) auto;
    align-items: start;
    gap: .65rem;
  }

  .invalid-actions {
    position: static;
  }

  .remove-video {
    width: 2.75rem;
    min-width: 2.75rem;
    min-height: 2.75rem;
    background: var(--surface);
    color: var(--ink);
  }
}

@media (max-width: 360px) {
  .wl-actions {
    gap: .25rem;
  }

  .play-all-btn {
    padding: .35rem .6rem;
    font-size: .76rem;
  }

  .ghost-action {
    padding: .35rem .35rem;
    font-size: .76rem;
  }
}

@media (prefers-reduced-motion: reduce) {
  .pull-indicator { position: static; height: auto; }
  .pull-indicator.is-visible { padding-bottom: .5rem; }
}
</style>
