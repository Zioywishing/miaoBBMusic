<script setup lang="ts">
import { Search, ArrowRight } from '@lucide/vue'
import type { ComponentPublicInstance } from 'vue'
import type { SearchPageViewModel } from '@/pages/search/types'
import VideoTile from '@/components/media/VideoTile.vue'
defineProps<{ model: SearchPageViewModel; loadMoreTrigger: (element: Element | ComponentPublicInstance | null) => void }>()
const emit = defineEmits<{ queryChange: [value: string]; submit: []; openVideo: [videoId: string]; retry: [] }>()
</script>
<template>
  <section :class="['search-page', { idle: model.status === 'idle' }]" aria-label="搜索视频">
    <div class="search-position"><form class="search-field" role="search" @submit.prevent="emit('submit')"><Search aria-hidden="true" /><input :value="model.query" type="search" aria-label="搜索关键词" placeholder="搜索视频" autocomplete="off" @input="emit('queryChange', ($event.target as HTMLInputElement).value)" /><button class="icon-button" type="submit" aria-label="搜索" :disabled="model.status === 'loading'"><ArrowRight /></button></form></div>
    <div class="search-content">
    <p class="search-status" role="status">{{ model.status === 'loading' ? '搜索中…' : model.status === 'error' && model.videos.length ? '暂时无法加载，请重试' : model.totalLabel }}</p>
    <div v-if="model.status === 'idle'" data-testid="search-idle"></div>
    <div v-else-if="model.status === 'error' && !model.videos.length" class="empty-state"><p>暂时无法加载搜索结果</p><button v-if="model.canRetry" @click="emit('retry')">重试</button></div>
    <div v-else-if="model.status === 'empty'" class="empty-state">没有找到相关视频</div>
    <div v-else class="results" aria-label="搜索结果" :aria-busy="model.status === 'loading'"><VideoTile v-for="video in model.videos" :key="video.videoId" :video="video" @open="emit('openVideo', $event)" /></div>
    <button v-if="model.status === 'error' && model.videos.length && model.canRetry" class="text-button" @click="emit('retry')">重试</button>
    <div v-if="model.hasMore" :ref="loadMoreTrigger" class="load-more" role="status" data-testid="load-more-trigger">继续下滑，加载更多</div>
    </div>
  </section>
</template>
<style scoped>
.search-page { --search-center-height: calc(100svh - 13rem); position: relative; min-height: var(--page-height, calc(100svh - 10rem)); }
.search-position { position: relative; z-index: 1; width: 100%; max-width: 36rem; margin: 0 auto; transform: translateY(0); transition: transform var(--motion-duration) var(--motion-easing), max-width var(--motion-duration) var(--motion-easing); }
.search-page.idle .search-position { max-width: 28rem; transform: translateY(max(0px, calc((var(--search-center-height) - 3rem) / 2 - 5svh))); }
.search-field { display: flex; align-items: center; gap: .75rem; width: 100%; margin: 0; border-bottom: 1px solid #bcbcbc; }
.search-field > svg { color: var(--muted); }
.search-field input { flex: 1; width: 100%; padding: .75rem 0; border: 0; outline: none; background: transparent; font-size: .9rem; }
.search-field:focus-within { border-bottom-color: var(--ink); }
.search-field button { color: var(--muted); }
.search-content { opacity: 1; transition: opacity var(--motion-duration) var(--motion-easing); transition-delay: var(--motion-duration); }
.idle .search-content { opacity: 0; visibility: hidden; }
.search-status { min-height: 3.5rem; margin: 0; padding: 1rem 0; font-size: .75rem; color: var(--muted); }
.results { display: grid; grid-template-columns: repeat(3, minmax(0, 1fr)); gap: 2rem 1.5rem; }
.load-more { padding: 2rem 0; color: var(--muted); font-size: .75rem; text-align: center; }
@media (max-width: 600px) { .search-page { --search-center-height: calc(100svh - 10rem); }.results { grid-template-columns: 1fr; gap: 1.25rem; }.search-field input { font-size: 1rem; } }
</style>
