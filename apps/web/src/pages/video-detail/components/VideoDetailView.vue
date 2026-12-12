<script setup lang="ts">
import { computed, onBeforeUnmount, onMounted, ref, watch } from 'vue'
import { ArrowLeft, Clock, X } from '@lucide/vue'
import CommentSection from '@/components/comments/CommentSection.vue'
import MediaCover from '@/components/media/MediaCover.vue'
import {
  UiAccordion,
  UiButton,
  UiIconButton,
  UiSegmented,
  UiSkeleton,
  type UiOption,
} from '@/components/ui'
import FavoritePickerDialog from '@/components/video/FavoritePickerDialog.vue'
import RelatedVideosList from '@/components/video/RelatedVideosList.vue'
import VideoInteractBar from '@/components/video/VideoInteractBar.vue'
import WatchQueuePanel from '@/components/video/WatchQueuePanel.vue'
import type { FavoriteFolderOption, VideoDetailViewModel } from '@/pages/video-detail/types'
import { useCommentsStore } from '@/stores/comments'
import type { MediaPreview } from '@/stores/media'
import type { VideoCardModel, VideoRelationModel, VideoStatsModel } from '@/types/app'
import type { QueueItem } from '@/types/queue'

const props = withDefaults(
  defineProps<{
    videoId: string
    status: 'loading' | 'ready' | 'error'
    detail: VideoDetailViewModel | null
    preview?: MediaPreview | null
    playPending?: string
    playError?: boolean
    favoritePending?: boolean
    expanded?: boolean
    docked?: boolean
    message?: string
    favoriteDialogOpen: boolean
    favoriteFolders: FavoriteFolderOption[]
    localCheckedIds?: string[]
    selectedFavoriteNodeId?: string
    alreadyFavorite: boolean
    related: VideoCardModel[]
    relatedStatus: 'loading' | 'ready' | 'error'
    resumePositionMs?: number | null
    resumeLabel?: string
    activePartId?: string
  }>(),
  {
    preview: null,
    playPending: '',
    playError: false,
    favoritePending: false,
    expanded: false,
    docked: false,
    message: '',
    localCheckedIds: () => [],
    selectedFavoriteNodeId: '',
    resumePositionMs: null,
    resumeLabel: '',
    activePartId: '',
  },
)

const emit = defineEmits<{
  back: []
  retry: []
  retryPlay: []
  retryRelated: []
  play: [partId: string]
  openFavorite: []
  closeFavorite: []
  saveLocalFavorites: [payload: { addNodeIds: string[]; removeNodeIds: string[] }]
  cloudFavoriteChanged: [payload: { favorited: boolean; delta: number }]
  stageHostChange: [el: HTMLElement | null]
  seek: [ms: number]
  resumeWatch: []
  dismissResume: []
  openVideo: [video: VideoCardModel]
  openQueueItem: [item: QueueItem, index: number]
  openSpace: [mid: string]
  relationChange: [relation: VideoRelationModel, stats: VideoStatsModel | null]
}>()

const commentsStore = useCommentsStore()
const mediaEntryRef = ref<HTMLElement | null>(null)
const stageHostRef = ref<HTMLElement | null>(null)
const mobileTab = ref<'info' | 'comments' | 'queue'>('info')

const mediaQuery =
  typeof window !== 'undefined' && typeof window.matchMedia === 'function'
    ? window.matchMedia('(min-width: 1000px)')
    : null
const isDesktop = ref(
  mediaQuery
    ? mediaQuery.matches
    : typeof window !== 'undefined'
      ? window.innerWidth >= 1000
      : true,
)

function onMediaChange(event: MediaQueryListEvent) {
  isDesktop.value = event.matches
}

watch(stageHostRef, (el) => {
  emit('stageHostChange', el)
})

onMounted(() => {
  if (mediaQuery) {
    isDesktop.value = mediaQuery.matches
    mediaQuery.addEventListener('change', onMediaChange)
  }
  if (stageHostRef.value) {
    emit('stageHostChange', stageHostRef.value)
  }
})

onBeforeUnmount(() => {
  mediaQuery?.removeEventListener('change', onMediaChange)
  emit('stageHostChange', null)
})

watch(
  () => props.videoId,
  () => {
    mobileTab.value = 'info'
  },
)

const presentation = computed(
  () =>
    props.detail ??
    (props.preview ? { ...props.preview, videoId: props.preview.mediaKey, parts: [] } : null),
)

const commentTotal = computed(
  () => commentsStore.byVideo[props.videoId]?.total ?? props.detail?.stats?.reply ?? 0,
)

const mobileTabOptions = computed<UiOption[]>(() => [
  { value: 'info', label: '简介与相关' },
  { value: 'comments', label: `评论 (${commentTotal.value})` },
  { value: 'queue', label: '分P与队列' },
])

function handleMobileTabChange(value: string | number) {
  if (value === 'comments' || value === 'queue') {
    mobileTab.value = value
  } else {
    mobileTab.value = 'info'
  }
}

function handleTimestampSeek(ms: number) {
  emit('seek', ms)
  const el = mediaEntryRef.value
  if (!el || typeof window === 'undefined') return
  const rect = el.getBoundingClientRect()
  if (rect.top < 0 || rect.bottom > window.innerHeight) {
    el.scrollIntoView({ behavior: 'smooth', block: 'nearest' })
  }
}
</script>

<template>
  <section class="detail-page" :inert="expanded" :aria-busy="status === 'loading'">
    <div class="detail-topbar" :class="{ 'is-desktop': isDesktop }">
      <UiButton class="text-button back" aria-label="返回上一页" @click="emit('back')">
        <ArrowLeft />返回
      </UiButton>
    </div>

    <div v-if="status === 'error'" class="empty-state">
      <p>视频信息加载失败</p>
      <UiButton @click="emit('retry')">重试</UiButton>
    </div>

    <div v-else class="watch-grid" :class="{ 'is-desktop': isDesktop }">
      <div class="watch-main">
        <div
          ref="mediaEntryRef"
          class="media-entry"
          :data-media-key="presentation?.videoId"
          data-media-kind="detail"
        >
          <MediaCover
            v-if="presentation"
            class="cover"
            presentation="detail"
            :media-key="presentation.videoId"
            :src="presentation.coverUrl"
            :alt="presentation.title"
            :aria-busy="!!playPending"
          />
          <UiSkeleton v-else cover />
          <div
            ref="stageHostRef"
            class="media-stage-host"
            :class="{ 'is-docked': docked }"
          />
        </div>

        <h1 v-if="presentation" class="video-title">{{ presentation.title }}</h1>
        <UiSkeleton v-else class="detail-title-skeleton" :lines="2" />

        <div v-if="status === 'loading'" class="detail-loading-meta">
          <p v-if="preview" class="uploader-preview">{{ preview.authorName }}</p>
          <UiSkeleton class="detail-interact-skeleton" :lines="3" />
        </div>

        <template v-else-if="detail">
          <VideoInteractBar
            :video-id="detail.videoId"
            :bvid="detail.bvid"
            :author-id="detail.authorId"
            :author-name="detail.authorName"
            :author-avatar="detail.authorAvatar"
            :plays="detail.plays"
            :danmaku-count="detail.danmakuCount"
            :pubdate="detail.pubdate"
            :stats="detail.stats"
            :relation="detail.relation"
            :already-favorite="alreadyFavorite"
            @open-favorite="emit('openFavorite')"
            @open-space="emit('openSpace', $event)"
            @relation-change="(rel, stats) => emit('relationChange', rel, stats)"
          />

          <div v-if="resumePositionMs !== null && resumeLabel" class="resume-banner" role="status">
            <span class="resume-info">
              <Clock />
              <span>上次看到 {{ resumeLabel }}</span>
            </span>
            <div class="resume-actions">
              <UiButton class="primary resume-btn" @click="emit('resumeWatch')">继续播放</UiButton>
              <UiIconButton
                class="resume-dismiss"
                aria-label="关闭续播提示"
                @click="emit('dismissResume')"
              >
                <X />
              </UiIconButton>
            </div>
          </div>
        </template>

        <p v-if="message" class="message error" role="alert">{{ message }}</p>
        <UiButton
          v-if="playError"
          class="text-button retry-play-btn"
          :loading="!!playPending"
          @click="emit('retryPlay')"
        >
          重试播放
        </UiButton>

        <template v-if="isDesktop">
          <UiSkeleton v-if="status === 'loading'" class="detail-content-skeleton" :lines="4" />
          <UiAccordion v-else-if="detail?.description" class="description" label="简介">
            <p>{{ detail.description }}</p>
          </UiAccordion>

          <CommentSection
            :video-id="videoId"
            :aid="detail?.aid ?? null"
            @seek="handleTimestampSeek"
          />
        </template>

        <div v-else class="mobile-tabs">
          <UiSegmented
            class="mobile-tab-bar"
            aria-label="视频详情分页"
            :model-value="mobileTab"
            :items="mobileTabOptions"
            @change="handleMobileTabChange"
          />

          <div v-if="mobileTab === 'info'" class="mobile-tab-panel">
            <UiSkeleton v-if="status === 'loading'" class="detail-content-skeleton" :lines="3" />
            <UiAccordion v-else-if="detail?.description" class="description" label="简介">
              <p>{{ detail.description }}</p>
            </UiAccordion>

            <RelatedVideosList
              :items="related"
              :status="relatedStatus"
              @retry="emit('retryRelated')"
              @open-video="emit('openVideo', $event)"
              @open-space="emit('openSpace', $event)"
            />
          </div>

          <div v-else-if="mobileTab === 'comments'" class="mobile-tab-panel">
            <CommentSection
              :video-id="videoId"
              :aid="detail?.aid ?? null"
              @seek="handleTimestampSeek"
            />
          </div>

          <div v-else class="mobile-tab-panel">
            <WatchQueuePanel
              :video-id="videoId"
              :parts="detail?.parts ?? []"
              :active-part-id="activePartId"
              :play-pending="playPending"
              always-show
              @play-part="emit('play', $event)"
              @open-queue-item="(item, index) => emit('openQueueItem', item, index)"
            />
          </div>
        </div>
      </div>

      <aside v-if="isDesktop" class="watch-side" aria-label="播放列表与相关推荐">
        <WatchQueuePanel
          v-if="detail"
          :video-id="videoId"
          :parts="detail.parts"
          :active-part-id="activePartId"
          :play-pending="playPending"
          @play-part="emit('play', $event)"
          @open-queue-item="(item, index) => emit('openQueueItem', item, index)"
        />

        <RelatedVideosList
          :items="related"
          :status="relatedStatus"
          @retry="emit('retryRelated')"
          @open-video="emit('openVideo', $event)"
          @open-space="emit('openSpace', $event)"
        />
      </aside>
    </div>

    <FavoritePickerDialog
      :open="favoriteDialogOpen"
      :video-id="videoId"
      :aid="detail?.aid ?? null"
      :favorite-folders="favoriteFolders"
      :local-checked-ids="localCheckedIds"
      :local-pending="favoritePending"
      :local-message="message"
      @close="emit('closeFavorite')"
      @save-local="emit('saveLocalFavorites', $event)"
      @cloud-changed="emit('cloudFavoriteChanged', $event)"
    />
  </section>
</template>

<style scoped>
.detail-page {
  width: 100%;
}

.detail-topbar {
  margin-bottom: .75rem;
}

.back {
  margin: -.75rem 0 0;
  font-size: .8rem;
}

.watch-grid {
  width: 100%;
}

.watch-grid.is-desktop {
  display: grid;
  grid-template-columns: minmax(0, 1fr) 22rem;
  gap: 2rem;
  align-items: start;
}

.watch-grid:not(.is-desktop) {
  max-width: 48rem;
  margin: 0 auto;
}

.watch-main {
  min-width: 0;
}

.watch-side {
  min-width: 0;
  display: grid;
  gap: 1.5rem;
}

.media-entry {
  position: relative;
  display: flow-root;
  width: 100%;
  aspect-ratio: 16 / 9;
  overflow: clip;
  border-radius: .25rem;
  background: var(--soft);
}

.media-entry > :deep(.ui-skeleton) {
  position: absolute;
  inset: 0;
  height: 100%;
  aspect-ratio: auto;
}

.media-stage-host {
  position: absolute;
  inset: 0;
  width: 100%;
  height: 100%;
  z-index: 1;
  pointer-events: none;
}

.media-stage-host.is-docked {
  pointer-events: auto;
}

.media-stage-host > :deep(.media-player-stage) {
  position: absolute;
  inset: 0;
  width: 100%;
  height: 100%;
}

.cover {
  position: absolute;
  inset: 0;
  height: 100%;
  display: grid;
  place-items: center;
  width: 100%;
  aspect-ratio: 16 / 9;
  padding: 0;
  overflow: hidden;
  border: 0;
  border-radius: .25rem;
  background: var(--soft);
}

.video-title {
  margin: 1.15rem 0 .65rem;
  font-size: 1.2rem;
  line-height: 1.45;
  overflow-wrap: anywhere;
}

.detail-title-skeleton {
  margin-top: 1.15rem;
}

.detail-loading-meta {
  display: grid;
  gap: .75rem;
  margin-top: .5rem;
}

.uploader-preview {
  font-size: .82rem;
  color: var(--muted);
}

.detail-interact-skeleton {
  margin-top: .25rem;
}

.detail-content-skeleton {
  margin: 1.25rem 0;
}

.resume-banner {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  justify-content: space-between;
  gap: .65rem;
  margin-top: .9rem;
  padding: .55rem .85rem;
  border: 1px solid var(--line);
  border-radius: var(--ui-radius, .25rem);
  background: var(--soft);
  font-size: .82rem;
}

.resume-info {
  display: inline-flex;
  align-items: center;
  gap: .45rem;
  color: var(--ink);
  font-variant-numeric: tabular-nums;
}

.resume-info svg {
  width: .95rem;
  height: .95rem;
  color: var(--muted);
}

.resume-actions {
  display: inline-flex;
  align-items: center;
  gap: .35rem;
}

.resume-btn {
  min-height: 2rem;
  padding: .25rem .7rem;
  font-size: .78rem;
}

.resume-dismiss {
  width: 2rem;
  min-height: 2rem;
  padding: .3rem;
  color: var(--muted);
}

.retry-play-btn {
  margin-top: .5rem;
}

.description {
  margin: 1.15rem 0 .25rem;
  font-size: .85rem;
}

.description p {
  margin-top: .75rem;
  color: var(--muted);
  white-space: pre-wrap;
  overflow-wrap: anywhere;
}

.mobile-tabs {
  display: grid;
  gap: 1rem;
  margin-top: 1rem;
}

.mobile-tab-bar {
  width: 100%;
}

.mobile-tab-panel {
  min-width: 0;
}

.detail-topbar:not(.is-desktop) {
  max-width: 48rem;
  margin: 0 auto .75rem;
}

@media (max-height: 760px) and (min-width: 751px) {
  .detail-topbar {
    margin-bottom: .35rem;
  }

  .video-title {
    margin-top: .8rem;
  }
}

@media (max-width: 600px) {
  .video-title {
    font-size: 1.05rem;
  }
}
</style>
