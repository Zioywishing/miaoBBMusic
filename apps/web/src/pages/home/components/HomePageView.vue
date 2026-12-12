<script setup lang="ts">
import { computed, type ComponentPublicInstance } from 'vue'
import { RefreshCw } from '@lucide/vue'
import VideoTile from '@/components/media/VideoTile.vue'
import { UiButton, UiSegmented, UiSkeleton } from '@/components/ui'
import type { HomePageViewModel } from '@/pages/home/types'
import type { FeedCategory } from '@/types/feed'

const props = defineProps<{
  model: HomePageViewModel
  loadMoreTrigger: (element: Element | ComponentPublicInstance | null) => void
}>()

const emit = defineEmits<{
  selectCategory: [category: FeedCategory]
  refresh: []
  loadMore: []
  retry: []
  openVideo: [videoId: string]
}>()

const categoryItems = computed(() => props.model.categories.map((item) => ({ value: item.id, label: item.label })))

function onCategoryChange(value: string | number) {
  emit('selectCategory', String(value) as FeedCategory)
}
</script>
<template>
  <section class="home-page" aria-label="发现音乐与视频">
    <header class="home-toolbar">
      <div class="category-scroll">
        <UiSegmented
          class="category-tabs"
          aria-label="发现分区"
          :model-value="model.activeCategory"
          :items="categoryItems"
          @change="onCategoryChange"
        />
      </div>
      <UiButton
        class="refresh-btn"
        :loading="model.refreshing"
        :disabled="model.status === 'loading' && !model.videos.length"
        @click="emit('refresh')"
      >
        <RefreshCw v-if="!model.refreshing" aria-hidden="true" />
        <span>换一换</span>
      </UiButton>
    </header>

    <div v-if="model.errorMessage && model.videos.length" class="inline-banner" role="alert">
      <span>{{ model.errorMessage }}</span>
      <UiButton class="text-button" @click="emit('retry')">重试</UiButton>
    </div>

    <div v-if="(model.status === 'loading' || model.status === 'idle') && !model.videos.length" class="feed-grid" aria-busy="true" aria-label="正在加载推荐视频">
      <article v-for="index in 8" :key="`skeleton-${index}`" class="feed-skeleton">
        <UiSkeleton cover />
        <UiSkeleton :lines="2" />
      </article>
    </div>

    <div v-else-if="model.status === 'error' && !model.videos.length" class="empty-state" role="alert">
      <p>{{ model.errorMessage || '暂时无法加载推荐内容' }}</p>
      <UiButton @click="emit('retry')">重试</UiButton>
    </div>

    <div v-else-if="model.status === 'empty'" class="empty-state">
      <p>当前分区暂无内容</p>
      <UiButton :loading="model.refreshing" @click="emit('refresh')">换一换</UiButton>
    </div>

    <template v-else>
      <div class="feed-grid" :aria-busy="model.refreshing || model.loadingMore" aria-label="推荐视频列表">
        <VideoTile
          v-for="video in model.videos"
          :key="video.videoId"
          :video="video"
          :play-count-label="video.playCountLabel"
          :danmaku-label="video.danmakuLabel"
          :rcmd-reason="video.rcmdReason"
          :author-id="video.authorId"
          @open="emit('openVideo', $event)"
        />
      </div>

      <div v-if="model.hasMore" :ref="loadMoreTrigger" class="feed-footer" data-testid="home-load-more">
        <UiButton class="load-more-btn" :loading="model.loadingMore" @click="emit('loadMore')">
          {{ model.loadingMore ? '加载中…' : '加载更多' }}
        </UiButton>
      </div>
      <p v-else class="feed-end">已显示全部推荐内容</p>
    </template>
  </section>
</template>
<style scoped>
.home-page { display: grid; gap: 1.5rem; align-content: start; }
.home-toolbar { display: flex; align-items: center; justify-content: space-between; gap: 1rem; min-width: 0; }
.category-scroll { min-width: 0; flex: 1; overflow-x: auto; scrollbar-width: none; }
.category-scroll::-webkit-scrollbar { display: none; }
.category-tabs { display: inline-flex; flex-wrap: nowrap; width: max-content; font-size: .82rem; }
.refresh-btn { flex-shrink: 0; font-size: .82rem; white-space: nowrap; }
.inline-banner { display: flex; align-items: center; justify-content: space-between; gap: 1rem; padding: .6rem .9rem; border: 1px solid var(--line); border-radius: .25rem; background: var(--soft); font-size: .8rem; color: var(--muted); }
.feed-grid { display: grid; grid-template-columns: repeat(auto-fill, minmax(15.5rem, 1fr)); gap: 1.75rem 1.25rem; contain: layout style; }
.feed-grid > :deep(.video-tile) { content-visibility: auto; contain-intrinsic-size: auto 16rem; }
.feed-skeleton { display: grid; gap: .6rem; min-width: 0; align-content: start; contain: layout style; content-visibility: auto; contain-intrinsic-size: auto 16rem; }
.feed-footer { display: flex; justify-content: center; padding: 1.25rem 0 .5rem; }
.load-more-btn { min-width: 8rem; font-size: .82rem; }
.feed-end { text-align: center; padding: 1.25rem 0 .5rem; font-size: .75rem; color: var(--muted); }
@media (max-width: 600px) {
  .home-page { gap: 1.15rem; }
  .home-toolbar { gap: .6rem; }
  .refresh-btn { padding: .4rem .65rem; font-size: .78rem; }
  .feed-grid { grid-template-columns: 1fr; gap: 1.25rem; }
  .feed-grid > :deep(.video-tile) { contain-intrinsic-size: auto 5.5rem; }
  .feed-skeleton { grid-template-columns: 7.5rem minmax(0, 1fr); gap: .75rem; align-items: start; contain-intrinsic-size: auto 5.5rem; }
}
</style>
