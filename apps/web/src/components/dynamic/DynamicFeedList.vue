<script setup lang="ts">
import { ref } from 'vue'
import { RotateCcw } from '@lucide/vue'
import DynamicFeedCard, {
  type DynamicImagePreviewPayload,
  type DynamicVideoOpenPayload,
} from '@/components/dynamic/DynamicFeedCard.vue'
import ImageGalleryLightbox from '@/components/media/ImageGalleryLightbox.vue'
import { UiButton, UiEmptyState, UiSkeleton } from '@/components/ui'
import type { DynamicFeedItem } from '@/types/dynamic'

defineOptions({ name: 'DynamicFeedList' })

withDefaults(
  defineProps<{
    items: DynamicFeedItem[]
    loading?: boolean
    loadingMore?: boolean
    hasMore?: boolean
    error?: string | null
    emptyText?: string
    likingIds?: ReadonlySet<string>
    showAuthorHeader?: boolean
  }>(),
  {
    loading: false,
    loadingMore: false,
    hasMore: false,
    error: null,
    emptyText: '暂无动态',
    likingIds: undefined,
    showAuthorHeader: true,
  },
)

const emit = defineEmits<{
  openVideo: [payload: DynamicVideoOpenPayload]
  openVideoId: [videoId: string]
  openUser: [mid: string]
  openComments: [videoId: string]
  like: [item: DynamicFeedItem]
  retry: []
}>()

const lightboxOpen = ref(false)
const lightboxImages = ref<string[]>([])
const lightboxIndex = ref(0)
const lightboxTriggerEl = ref<HTMLElement | null>(null)

function handlePreviewImages(payload: DynamicImagePreviewPayload) {
  if (!payload.images.length) return
  lightboxImages.value = payload.images
  lightboxIndex.value = payload.index
  lightboxTriggerEl.value = payload.triggerEl ?? null
  lightboxOpen.value = true
}

function handleCloseLightbox() {
  lightboxOpen.value = false
  lightboxTriggerEl.value = null
}
</script>

<template>
  <div class="dynamic-feed-list" data-testid="dynamic-feed-list">
    <div v-if="loading && items.length === 0" class="skeleton-stream" aria-busy="true">
      <div v-for="i in 3" :key="i" class="skeleton-card">
        <div class="skeleton-head">
          <UiSkeleton width="2.25rem" height="2.25rem" class="skeleton-avatar" label="正在加载动态" />
          <UiSkeleton width="9rem" height="1rem" label="正在加载作者" />
        </div>
        <UiSkeleton :lines="2" label="正在加载动态正文" />
        <UiSkeleton width="100%" height="9rem" label="正在加载动态媒体" />
      </div>
    </div>

    <div v-else-if="error && items.length === 0" class="error-state" role="alert">
      <p>{{ error }}</p>
      <UiButton @click="emit('retry')">
        <RotateCcw />
        <span>重试</span>
      </UiButton>
    </div>

    <UiEmptyState v-else-if="items.length === 0">
      {{ emptyText }}
    </UiEmptyState>

    <div v-else class="feed-stream">
      <DynamicFeedCard
        v-for="item in items"
        :key="item.id"
        :item="item"
        :liking="Boolean(likingIds?.has(item.id))"
        :show-author-header="showAuthorHeader"
        @open-video="emit('openVideo', $event)"
        @open-video-id="emit('openVideoId', $event)"
        @open-user="emit('openUser', $event)"
        @open-comments="emit('openComments', $event)"
        @like="emit('like', $event)"
        @preview-images="handlePreviewImages"
      />

      <slot name="footer" />

      <p v-if="loadingMore" class="stream-status" role="status">正在加载更多动态…</p>
      <p v-else-if="!hasMore" class="stream-end">已经到底了</p>
    </div>

    <ImageGalleryLightbox
      :images="lightboxImages"
      :initial-index="lightboxIndex"
      :open="lightboxOpen"
      :return-focus-el="lightboxTriggerEl"
      aria-label="动态图片预览"
      image-alt="动态原图"
      test-id="dynamic-lightbox"
      @close="handleCloseLightbox"
    />
  </div>
</template>

<style scoped>
.dynamic-feed-list {
  width: min(100%, 46rem);
  margin: 0 auto;
  min-width: 0;
}

.skeleton-stream {
  display: grid;
  gap: .75rem;
}

.skeleton-card {
  display: grid;
  gap: .75rem;
  padding: 1rem 1.25rem;
  border-radius: var(--radius-lg, 1rem);
  background: var(--surface-1, var(--surface));
  border: 1px solid var(--border-subtle, var(--line));
  box-shadow: var(--shadow-sm);
}

.skeleton-head {
  display: flex;
  align-items: center;
  gap: .65rem;
}

.skeleton-avatar :deep(.ui-skeleton-line) {
  border-radius: 50%;
}

.error-state {
  display: grid;
  justify-items: center;
  gap: .75rem;
  padding: 2.5rem 1rem;
  color: var(--muted);
  font-size: .86rem;
  text-align: center;
}

.feed-stream {
  display: grid;
  gap: .75rem;
  min-width: 0;
}

.stream-status,
.stream-end {
  margin: 0;
  padding: 1.25rem 0 .75rem;
  color: var(--muted-2, var(--muted));
  font-size: .76rem;
  text-align: center;
}

@media (max-width: 600px) {
  .skeleton-card {
    padding: .9rem 1rem;
    border-radius: var(--radius-md, .75rem);
  }
}
</style>
