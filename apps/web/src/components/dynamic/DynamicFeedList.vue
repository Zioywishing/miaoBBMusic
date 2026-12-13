<script lang="ts">
import type { InjectionKey } from 'vue'

export interface DynamicCommentCountDeltaPayload {
  dynamicId: string
  delta: number
}

export const DYNAMIC_COMMENT_COUNT_ADJUST_KEY: InjectionKey<
  (payload: DynamicCommentCountDeltaPayload) => void
> = Symbol('dynamic-comment-count-adjust')
</script>

<script setup lang="ts">
import { computed, getCurrentInstance, inject, onDeactivated, ref, watch } from 'vue'
import { routeLocationKey, routerKey } from 'vue-router'
import { RotateCcw } from '@lucide/vue'
import CommentSection from '@/components/comments/CommentSection.vue'
import DynamicArticleDrawer from '@/components/dynamic/DynamicArticleDrawer.vue'
import DynamicFeedCard, {
  type DynamicImagePreviewPayload,
  type DynamicVideoOpenPayload,
} from '@/components/dynamic/DynamicFeedCard.vue'
import ImageGalleryLightbox from '@/components/media/ImageGalleryLightbox.vue'
import { UiButton, UiDrawer, UiEmptyState, UiSkeleton } from '@/components/ui'
import type { DynamicArticleDetail, DynamicFeedItem } from '@/types/dynamic'

defineOptions({ name: 'DynamicFeedList' })

const props = withDefaults(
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
  openLive: [roomId: number]
  openUser: [mid: string]
  openComments: [videoId: string]
  commentCountDelta: [payload: DynamicCommentCountDeltaPayload]
  like: [item: DynamicFeedItem]
  retry: []
}>()

const instance = getCurrentInstance()
const route = inject(routeLocationKey, null)
const router = inject(routerKey, undefined)

const lightboxOpen = ref(false)
const lightboxImages = ref<string[]>([])
const lightboxIndex = ref(0)
const lightboxTriggerEl = ref<HTMLElement | null>(null)

const activeCommentId = ref<string | null>(null)
const activeCommentSnapshot = ref<DynamicFeedItem | null>(null)
const activeArticleItem = ref<DynamicFeedItem | null>(null)
const localCountDeltas = ref<Record<string, number>>({})

watch(
  () => props.items,
  (nextItems, prevItems) => {
    if (!Object.keys(localCountDeltas.value).length) return
    const prevById = new Map((prevItems ?? []).map((item) => [item.id, item.commentCount]))
    const cleaned: Record<string, number> = {}
    for (const item of nextItems) {
      const existing = localCountDeltas.value[item.id]
      if (!existing) continue
      const prevCount = prevById.get(item.id)
      if (prevCount === undefined || prevCount === item.commentCount) {
        cleaned[item.id] = existing
      }
    }
    localCountDeltas.value = cleaned
  },
)

const displayItems = computed<DynamicFeedItem[]>(() => {
  const deltas = localCountDeltas.value
  if (!Object.keys(deltas).length) return props.items
  return props.items.map((item) => {
    const delta = deltas[item.id]
    if (!delta) return item
    return {
      ...item,
      commentCount: Math.max(0, item.commentCount + delta),
    }
  })
})

const activeCommentItem = computed<DynamicFeedItem | null>(() => {
  const id = activeCommentId.value
  if (!id) return null
  const live = displayItems.value.find((item) => item.id === id)
  if (live) return live
  const snap = activeCommentSnapshot.value
  if (!snap || snap.id !== id) return null
  const delta = localCountDeltas.value[id] ?? 0
  return delta ? { ...snap, commentCount: Math.max(0, snap.commentCount + delta) } : snap
})

const activeCommentOid = computed(() => {
  const item = activeCommentItem.value
  if (!item) return ''
  const explicit = item.commentIdStr?.trim() ?? ''
  if (explicit) return explicit
  if ((item.kind === 'forward' || item.kind === 'word') && /^\d+$/.test(item.id.trim())) {
    return item.id.trim()
  }
  return ''
})

const activeCommentType = computed<number>(() => {
  const item = activeCommentItem.value
  if (!item) return 0
  if (typeof item.commentType === 'number' && Number.isFinite(item.commentType) && item.commentType > 0) {
    return Math.floor(item.commentType)
  }
  if ((item.kind === 'forward' || item.kind === 'word') && /^\d+$/.test(item.id.trim())) {
    return 17
  }
  return 0
})

function formatDrawerCount(count: number): string {
  if (count >= 100_000_000) return `${(count / 100_000_000).toFixed(1).replace(/\.0$/, '')}亿`
  if (count >= 10_000) return `${(count / 10_000).toFixed(1).replace(/\.0$/, '')}万`
  return String(count)
}

const drawerTitle = computed(() => {
  const count = activeCommentItem.value?.commentCount ?? 0
  return count > 0 ? `评论 · ${formatDrawerCount(count)}` : '评论'
})

function handleOpenDynamicComments(item: DynamicFeedItem) {
  activeArticleItem.value = null
  activeCommentId.value = item.id
  activeCommentSnapshot.value = item
}

function closeCommentDrawer() {
  activeCommentId.value = null
  activeCommentSnapshot.value = null
}

function handleOpenArticle(item: DynamicFeedItem) {
  closeCommentDrawer()
  activeArticleItem.value = item
}

function closeArticleDrawer() {
  activeArticleItem.value = null
}

function handleArticleOpenComments(detail: DynamicArticleDetail | null) {
  const source = activeArticleItem.value
  closeArticleDrawer()
  if (!source) return
  const enriched: DynamicFeedItem = detail
    ? {
        ...source,
        commentIdStr: detail.commentIdStr ?? source.commentIdStr,
        commentType: detail.commentType ?? source.commentType,
        commentCount: detail.commentCount || source.commentCount,
      }
    : source
  if (enriched.commentIdStr && enriched.commentType) {
    handleOpenDynamicComments(enriched)
  } else if (/^\d+$/.test(enriched.id.trim())) {
    handleOpenDynamicComments({
      ...enriched,
      commentIdStr: enriched.id.trim(),
      commentType: enriched.commentType ?? 17,
    })
  }
}

function handleOpenVideo(payload: DynamicVideoOpenPayload) {
  closeCommentDrawer()
  closeArticleDrawer()
  emit('openVideo', payload)
  if (!instance?.vnode.props?.onOpenVideo && payload.videoId) {
    void router?.push(`/video/${encodeURIComponent(payload.videoId)}`)
  }
}

function handleOpenVideoId(videoId: string) {
  const trimmed = videoId.trim()
  if (!trimmed) return
  closeCommentDrawer()
  closeArticleDrawer()
  emit('openVideoId', trimmed)
  if (!instance?.vnode.props?.onOpenVideoId) {
    void router?.push(`/video/${encodeURIComponent(trimmed)}`)
  }
}

function handleOpenLive(roomId: number) {
  if (!roomId || roomId <= 0) return
  closeCommentDrawer()
  closeArticleDrawer()
  emit('openLive', roomId)
  if (!instance?.vnode.props?.onOpenLive) {
    void router?.push(`/live/${roomId}`)
  }
}

function handleOpenUser(mid: string) {
  const trimmed = mid.trim()
  if (!trimmed) return
  closeCommentDrawer()
  closeArticleDrawer()
  emit('openUser', trimmed)
  if (!instance?.vnode.props?.onOpenUser) {
    void router?.push(`/space/${encodeURIComponent(trimmed)}`)
  }
}

function handleCommentCountDelta(delta: number) {
  const id = activeCommentId.value
  if (!id || !delta) return
  const hasParentListener = Boolean(instance?.vnode.props?.onCommentCountDelta)
  if (!hasParentListener) {
    const next = (localCountDeltas.value[id] ?? 0) + delta
    localCountDeltas.value = { ...localCountDeltas.value, [id]: next }
  }
  emit('commentCountDelta', { dynamicId: id, delta })
}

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

if (route) {
  watch(
    () => route.fullPath,
    () => {
      if (activeCommentId.value) {
        closeCommentDrawer()
      }
      if (activeArticleItem.value) {
        closeArticleDrawer()
      }
    },
  )
}

onDeactivated(() => {
  closeCommentDrawer()
  closeArticleDrawer()
  handleCloseLightbox()
})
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
        v-for="item in displayItems"
        :key="item.id"
        :item="item"
        :liking="Boolean(likingIds?.has(item.id))"
        :show-author-header="showAuthorHeader"
        @open-video="handleOpenVideo"
        @open-video-id="handleOpenVideoId"
        @open-live="handleOpenLive"
        @open-article="handleOpenArticle"
        @open-user="handleOpenUser"
        @open-comments="emit('openComments', $event)"
        @open-dynamic-comments="handleOpenDynamicComments"
        @like="emit('like', $event)"
        @preview-images="handlePreviewImages"
      />

      <slot name="footer" />

      <p v-if="loadingMore" class="stream-status" role="status">正在加载更多动态…</p>
      <p v-else-if="!hasMore" class="stream-end">已经到底了</p>
    </div>

    <UiDrawer
      v-if="activeCommentItem && activeCommentOid && activeCommentType > 0"
      :title="drawerTitle"
      data-testid="dynamic-comments-drawer"
      @close="closeCommentDrawer"
    >
      <CommentSection
        :oid="activeCommentOid"
        :reply-type="activeCommentType"
        :author-mid="activeCommentItem.authorMid || null"
        hide-heading
        force-show
        @comment-count-delta="handleCommentCountDelta"
        @navigate-away="closeCommentDrawer"
      />
    </UiDrawer>

    <DynamicArticleDrawer
      :open="Boolean(activeArticleItem)"
      :dynamic-id="activeArticleItem?.id ?? null"
      :fallback-title="activeArticleItem?.title ?? null"
      :fallback-author-mid="activeArticleItem?.authorMid ?? ''"
      :fallback-author-name="activeArticleItem?.authorName ?? ''"
      :fallback-pub-time="activeArticleItem?.pubTimeLabel ?? ''"
      :fallback-comment-count="activeArticleItem?.commentCount ?? 0"
      :can-open-comments="Boolean(activeArticleItem && (activeArticleItem.commentIdStr || /^\d+$/.test(activeArticleItem.id.trim())))"
      @close="closeArticleDrawer"
      @open-comments="handleArticleOpenComments"
      @open-video-id="handleOpenVideoId"
      @open-user="handleOpenUser"
    />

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

.feed-stream,
.skeleton-stream {
  display: grid;
  grid-template-columns: minmax(0, 1fr);
  gap: .85rem;
  min-width: 0;
}

.skeleton-card {
  display: grid;
  gap: .75rem;
  padding: 1rem 1.25rem;
  border-radius: var(--radius-lg, 1rem);
  background: var(--surface-1, var(--surface));
  border: 1px solid var(--border-subtle, var(--line));
}

.skeleton-head {
  display: flex;
  align-items: center;
  gap: .75rem;
}

.skeleton-avatar :deep(.ui-skeleton-line) {
  border-radius: 50%;
}

.error-state {
  display: grid;
  justify-items: center;
  gap: .75rem;
  padding: 2.25rem 1rem;
  color: var(--muted);
  font-size: var(--text-body, .875rem);
  text-align: center;
}

.stream-status,
.stream-end {
  margin: .35rem 0 0;
  padding: .65rem 0;
  text-align: center;
  font-size: var(--text-micro, .75rem);
  color: var(--ink-tertiary, var(--muted));
}
</style>
