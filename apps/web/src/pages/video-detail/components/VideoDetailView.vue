<script setup lang="ts">
import { computed, onBeforeUnmount, onMounted, ref, watch } from 'vue'
import { ArrowLeft, Clock, X } from '@lucide/vue'
import CommentSection from '@/components/comments/CommentSection.vue'
import { parseCommentRichText } from '@/components/comments/richText'
import MediaCover from '@/components/media/MediaCover.vue'
import SubtitleLyricsPanel from '@/components/subtitles/SubtitleLyricsPanel.vue'
import {
  UiAccordion,
  UiButton,
  UiIconButton,
  UiSkeleton,
} from '@/components/ui'
import FavoritePickerDialog from '@/components/video/FavoritePickerDialog.vue'
import RelatedVideosList from '@/components/video/RelatedVideosList.vue'
import VideoInteractBar from '@/components/video/VideoInteractBar.vue'
import WatchQueuePanel from '@/components/video/WatchQueuePanel.vue'
import type { FavoriteFolderOption, VideoDetailViewModel } from '@/pages/video-detail/types'
import { useCommentsStore } from '@/stores/comments'
import type { MediaPreview } from '@/stores/media'
import { useQueueStore } from '@/stores/queue'
import { useSettingsStore } from '@/stores/settings'
import { useSubtitlesStore, type SubtitleLoopRange } from '@/stores/subtitles'
import type { VideoCardModel, VideoRelationModel, VideoSeasonEpisodeModel, VideoStatsModel } from '@/types/app'
import { usePlayerStore } from '@/stores/player'
import type { QueueItem } from '@/types/queue'
import type { VideoChapter } from '@/types/subtitles'

type MobileTabId = 'info' | 'comments' | 'queue' | 'subtitles'
type DesktopSideTabId = 'browse' | 'subtitles'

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
  addQueue: []
  stageHostChange: [el: HTMLElement | null]
  seek: [ms: number]
  loopLine: [range: SubtitleLoopRange | null]
  resumeWatch: []
  dismissResume: []
  openVideo: [video: VideoCardModel]
  openVideoRef: [videoId: string]
  openQueueItem: [item: QueueItem, index: number]
  selectSeasonEpisode: [episode: VideoSeasonEpisodeModel]
  openSpace: [mid: string]
  relationChange: [relation: VideoRelationModel, stats: VideoStatsModel | null]
}>()

const commentsStore = useCommentsStore()
const queueStore = useQueueStore()
const settingsStore = useSettingsStore()
const subtitlesStore = useSubtitlesStore()
const playerStore = usePlayerStore()

const mediaEntryRef = ref<HTMLElement | null>(null)
const stageHostRef = ref<HTMLElement | null>(null)
const mobileTab = ref<MobileTabId>('info')
const desktopSideTab = ref<DesktopSideTabId>('browse')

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
    desktopSideTab.value = 'browse'
  },
)

const presentation = computed(
  () =>
    props.detail ??
    (props.preview ? { ...props.preview, videoId: props.preview.mediaKey, parts: [] } : null),
)

const showComments = computed(() => settingsStore.showComments)
const showRelated = computed(() => settingsStore.showRelated)
const showSubtitles = computed(() => settingsStore.showSubtitles)
const showResumePrompt = computed(() => settingsStore.showResumePrompt)
const showVideoChapters = computed(() => settingsStore.showVideoChapters)
const activeChapters = computed<VideoChapter[]>(() => {
  if (!showVideoChapters.value) return []
  if (playerStore.session?.videoId !== props.videoId) return []
  const currentPart = props.activePartId?.trim() || ''
  if (currentPart && subtitlesStore.chaptersCid && subtitlesStore.chaptersCid !== currentPart) {
    return []
  }
  return subtitlesStore.chapters
})
const hasChapters = computed(() => activeChapters.value.length > 0)
const activeWatchPositionMs = computed(() =>
  playerStore.session?.videoId === props.videoId ? playerStore.session.positionMs : 0,
)
const activeWatchDurationMs = computed(() =>
  playerStore.session?.videoId === props.videoId ? playerStore.session.durationMs : 0,
)

function handleToggleChapterLoop(chapter: VideoChapter) {
  const startMs = Math.max(0, Math.round(chapter.fromMs))
  const dur = activeWatchDurationMs.value
  const rawEnd = Math.max(Math.round(chapter.toMs), startMs + 600)
  const endMs = dur > 0 ? Math.min(dur, rawEnd) : rawEnd
  const active = subtitlesStore.activeLoopRange
  if (
    active &&
    Math.abs(active.startMs - startMs) <= 250 &&
    Math.abs(active.endMs - endMs) <= 250
  ) {
    subtitlesStore.requestLoopRange(null, { kind: 'chapter' })
    emit('loopLine', null)
    return
  }
  const range = { startMs, endMs }
  subtitlesStore.requestLoopRange(range, { kind: 'chapter', label: chapter.title })
  emit('loopLine', range)
}

const descriptionSegments = computed(() =>
  props.detail?.description
    ? parseCommentRichText(props.detail.description, { allowLinks: true, allowVideoRefs: true })
    : [],
)

function handleDescriptionVideoRef(targetVideoId: string) {
  const id = targetVideoId.trim()
  if (!id) return
  if (id.toLowerCase() === props.videoId.toLowerCase()) return
  if (props.detail?.bvid && id.toLowerCase() === props.detail.bvid.toLowerCase()) return
  emit('openVideoRef', id)
}

const isMultipart = computed(() => (props.detail?.parts.length ?? 0) > 1)
const activePartNumber = computed(() => {
  const parts = props.detail?.parts ?? []
  if (!parts.length || !props.activePartId) return 1
  const idx = parts.findIndex((part) => part.partId === props.activePartId)
  return idx >= 0 ? idx + 1 : 1
})
const hasSeason = computed(() =>
  Boolean(props.detail?.season && props.detail.season.sections.some((section) => section.episodes.length > 0)),
)
const hasPartsOrQueue = computed(
  () => hasChapters.value || hasSeason.value || isMultipart.value || queueStore.items.length > 0,
)
const hasDesktopBrowseContent = computed(() => showRelated.value || hasPartsOrQueue.value)
const hasDesktopSide = computed(() => showSubtitles.value || hasDesktopBrowseContent.value)
const isZenDesktop = computed(() => isDesktop.value && !hasDesktopSide.value)
const showDesktopSideTabs = computed(() => showSubtitles.value && hasDesktopBrowseContent.value)

const commentTotal = computed(
  () => commentsStore.byVideo[props.videoId]?.total ?? props.detail?.stats?.reply ?? 0,
)

const queueTabLabel = computed(() => {
  if (hasChapters.value && !hasSeason.value && !isMultipart.value) return '章节'
  if (hasSeason.value && !isMultipart.value) return '合集'
  if (!hasChapters.value && !hasSeason.value && !isMultipart.value && queueStore.items.length > 0) return '队列'
  return '选集'
})

const hasSubtitleTracks = computed(() => showSubtitles.value && subtitlesStore.hasTracks)

const mobileTabs = computed<
  Array<{ value: MobileTabId; label: string; countLabel?: string; dot?: boolean }>
>(() => {
  const tabs: Array<{ value: MobileTabId; label: string; countLabel?: string; dot?: boolean }> = [
    { value: 'info', label: '简介' },
  ]
  if (showComments.value) {
    tabs.push({
      value: 'comments',
      label: '评论',
      countLabel: commentTotal.value > 0 ? formatCompactTabCount(commentTotal.value) : '',
    })
  }
  if (hasPartsOrQueue.value) {
    tabs.push({ value: 'queue', label: queueTabLabel.value })
  }
  if (showSubtitles.value) {
    tabs.push({ value: 'subtitles', label: '字幕', dot: hasSubtitleTracks.value })
  }
  return tabs
})

const showMobileTabBar = computed(() => mobileTabs.value.length > 1)

watch(
  mobileTabs,
  (tabs) => {
    if (!tabs.some((tab) => tab.value === mobileTab.value)) {
      mobileTab.value = 'info'
    }
  },
  { immediate: true },
)

watch(
  [showSubtitles, hasDesktopBrowseContent] as const,
  ([subtitles, browse]) => {
    if (!subtitles) {
      desktopSideTab.value = 'browse'
    } else if (!browse) {
      desktopSideTab.value = 'subtitles'
    }
  },
  { immediate: true },
)

function formatCompactTabCount(count: number): string {
  if (count >= 10_000) return `${(count / 10_000).toFixed(1).replace(/\.0$/, '')}万`
  if (count >= 1_000) return `${(count / 1_000).toFixed(1).replace(/\.0$/, '')}k`
  return String(count)
}

function handleTimestampSeek(ms: number) {
  emit('seek', ms)
  const el = mediaEntryRef.value
  if (!el || typeof window === 'undefined') return
  const rect = el.getBoundingClientRect()
  if (rect.top < 0 || rect.bottom > window.innerHeight) {
    const reduced = typeof window.matchMedia === 'function' && window.matchMedia('(prefers-reduced-motion: reduce)').matches
    el.scrollIntoView({ behavior: reduced ? 'auto' : 'smooth', block: 'nearest' })
  }
}
</script>

<template>
  <section class="detail-page" :inert="expanded" :aria-busy="status === 'loading'">
    <div
      class="detail-topbar"
      :class="{ 'is-desktop': isDesktop && hasDesktopSide, 'is-zen': isZenDesktop }"
    >
      <UiButton class="text-button back" aria-label="返回上一页" @click="emit('back')">
        <ArrowLeft />返回
      </UiButton>
    </div>

    <div v-if="status === 'error'" class="empty-state">
      <p>视频信息加载失败</p>
      <UiButton @click="emit('retry')">重试</UiButton>
    </div>

    <div
      v-else
      class="watch-grid"
      :class="{ 'is-desktop': isDesktop && hasDesktopSide, 'is-zen': isZenDesktop }"
    >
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
            :aid="detail.aid ?? null"
            :title="detail.title"
            :cover-url="detail.coverUrl"
            :part-number="activePartNumber"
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
            @add-queue="emit('addQueue')"
            @open-space="emit('openSpace', $event)"
            @relation-change="(rel, stats) => emit('relationChange', rel, stats)"
          />

          <div
            v-if="showResumePrompt && resumePositionMs !== null && resumeLabel"
            class="resume-banner"
            role="status"
          >
            <span class="resume-info">
              <Clock aria-hidden="true" />
              <span>上次看到 {{ resumeLabel }}</span>
            </span>
            <div class="resume-actions">
              <UiButton class="text-button resume-btn" @click="emit('resumeWatch')">继续播放</UiButton>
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
            <p class="description-body" data-testid="description-body">
              <template v-for="(seg, idx) in descriptionSegments" :key="idx">
                <button
                  v-if="seg.type === 'timestamp'"
                  type="button"
                  class="rich-inline-btn is-timestamp"
                  :aria-label="`跳转到 ${seg.text}`"
                  @click="handleTimestampSeek(seg.ms)"
                >{{ seg.text }}</button>
                <button
                  v-else-if="seg.type === 'videoRef'"
                  type="button"
                  class="rich-inline-btn is-video-ref"
                  :aria-label="`打开视频 ${seg.videoId}`"
                  @click="handleDescriptionVideoRef(seg.videoId)"
                >{{ seg.text }}</button>
                <a
                  v-else-if="seg.type === 'link'"
                  class="rich-inline-link"
                  :href="seg.href"
                  target="_blank"
                  rel="noopener noreferrer"
                >{{ seg.text }}</a>
                <template v-else>{{ seg.text }}</template>
              </template>
            </p>
          </UiAccordion>

          <CommentSection
            v-if="showComments"
            :video-id="videoId"
            :aid="detail?.aid ?? null"
            :author-mid="detail?.authorId ?? null"
            @seek="handleTimestampSeek"
          />
        </template>

        <div v-else class="mobile-tabs">
          <div
            v-if="showMobileTabBar"
            class="mobile-tab-bar"
            role="tablist"
            aria-label="视频详情分页"
          >
            <button
              v-for="tab in mobileTabs"
              :key="tab.value"
              type="button"
              role="tab"
              class="mobile-tab"
              :class="{ 'is-active': mobileTab === tab.value }"
              :aria-selected="mobileTab === tab.value"
              @click="mobileTab = tab.value"
            >
              <span>{{ tab.label }}</span>
              <span v-if="tab.countLabel" class="tab-count">{{ tab.countLabel }}</span>
              <span v-if="tab.dot" class="tab-dot" aria-hidden="true" />
            </button>
          </div>

          <div v-if="mobileTab === 'info'" class="mobile-tab-panel">
            <UiSkeleton v-if="status === 'loading'" class="detail-content-skeleton" :lines="3" />
            <UiAccordion v-else-if="detail?.description" class="description" label="简介">
              <p class="description-body" data-testid="description-body">
                <template v-for="(seg, idx) in descriptionSegments" :key="idx">
                  <button
                    v-if="seg.type === 'timestamp'"
                    type="button"
                    class="rich-inline-btn is-timestamp"
                    :aria-label="`跳转到 ${seg.text}`"
                    @click="handleTimestampSeek(seg.ms)"
                  >{{ seg.text }}</button>
                  <button
                    v-else-if="seg.type === 'videoRef'"
                    type="button"
                    class="rich-inline-btn is-video-ref"
                    :aria-label="`打开视频 ${seg.videoId}`"
                    @click="handleDescriptionVideoRef(seg.videoId)"
                  >{{ seg.text }}</button>
                  <a
                    v-else-if="seg.type === 'link'"
                    class="rich-inline-link"
                    :href="seg.href"
                    target="_blank"
                    rel="noopener noreferrer"
                  >{{ seg.text }}</a>
                  <template v-else>{{ seg.text }}</template>
                </template>
              </p>
            </UiAccordion>

            <RelatedVideosList
              v-if="showRelated"
              :items="related"
              :status="relatedStatus"
              @retry="emit('retryRelated')"
              @open-video="emit('openVideo', $event)"
              @open-space="emit('openSpace', $event)"
            />
          </div>

          <div v-else-if="mobileTab === 'comments' && showComments" class="mobile-tab-panel">
            <CommentSection
              :video-id="videoId"
              :aid="detail?.aid ?? null"
              :author-mid="detail?.authorId ?? null"
              @seek="handleTimestampSeek"
            />
          </div>

          <div v-else-if="mobileTab === 'queue' && hasPartsOrQueue" class="mobile-tab-panel">
            <WatchQueuePanel
              :video-id="videoId"
              :parts="detail?.parts ?? []"
              :season="detail?.season ?? null"
              :chapters="activeChapters"
              :show-video-chapters="showVideoChapters"
              :position-ms="activeWatchPositionMs"
              :duration-ms="activeWatchDurationMs"
              :active-loop="subtitlesStore.activeLoopRange"
              :author-name="detail?.authorName ?? ''"
              :video-title="detail?.title ?? ''"
              :cover-url="detail?.coverUrl ?? ''"
              :active-part-id="activePartId"
              :play-pending="playPending"
              always-show
              @play-part="emit('play', $event)"
              @open-queue-item="(item, index) => emit('openQueueItem', item, index)"
              @select-season-episode="emit('selectSeasonEpisode', $event)"
              @seek="handleTimestampSeek"
              @toggle-chapter-loop="handleToggleChapterLoop"
            />
          </div>

          <div v-else-if="mobileTab === 'subtitles' && showSubtitles" class="mobile-tab-panel">
            <SubtitleLyricsPanel
              :video-id="videoId"
              :bvid="detail?.bvid"
              :aid="detail?.aid ?? null"
              :part-id="activePartId"
              :video-title="detail?.title ?? ''"
              :author-name="detail?.authorName ?? ''"
              @seek="handleTimestampSeek"
              @loop-line="emit('loopLine', $event)"
            />
          </div>
        </div>
      </div>

      <aside
        v-if="isDesktop && hasDesktopSide"
        class="watch-side"
        aria-label="播放列表、相关推荐与字幕"
      >
        <div
          v-if="showDesktopSideTabs"
          class="side-tab-bar"
          role="tablist"
          aria-label="右侧栏切换"
        >
          <button
            type="button"
            role="tab"
            class="side-tab"
            :class="{ 'is-active': desktopSideTab === 'browse' }"
            :aria-selected="desktopSideTab === 'browse'"
            @click="desktopSideTab = 'browse'"
          >
            相关与选集
          </button>
          <button
            type="button"
            role="tab"
            class="side-tab"
            :class="{ 'is-active': desktopSideTab === 'subtitles' }"
            :aria-selected="desktopSideTab === 'subtitles'"
            @click="desktopSideTab = 'subtitles'"
          >
            <span>字幕</span>
            <span v-if="hasSubtitleTracks" class="tab-dot" aria-hidden="true" />
          </button>
        </div>

        <template v-if="desktopSideTab === 'browse' && hasDesktopBrowseContent">
          <WatchQueuePanel
            v-if="detail && hasPartsOrQueue"
            :video-id="videoId"
            :parts="detail.parts"
            :season="detail.season ?? null"
            :chapters="activeChapters"
            :show-video-chapters="showVideoChapters"
            :position-ms="activeWatchPositionMs"
            :duration-ms="activeWatchDurationMs"
            :active-loop="subtitlesStore.activeLoopRange"
            :author-name="detail.authorName"
            :video-title="detail.title"
            :cover-url="detail.coverUrl"
            :active-part-id="activePartId"
            :play-pending="playPending"
            @play-part="emit('play', $event)"
            @open-queue-item="(item, index) => emit('openQueueItem', item, index)"
            @select-season-episode="emit('selectSeasonEpisode', $event)"
            @seek="handleTimestampSeek"
            @toggle-chapter-loop="handleToggleChapterLoop"
          />

          <RelatedVideosList
            v-if="showRelated"
            :items="related"
            :status="relatedStatus"
            @retry="emit('retryRelated')"
            @open-video="emit('openVideo', $event)"
            @open-space="emit('openSpace', $event)"
          />
        </template>

        <SubtitleLyricsPanel
          v-else-if="showSubtitles"
          :video-id="videoId"
          :bvid="detail?.bvid"
          :aid="detail?.aid ?? null"
          :part-id="activePartId"
          :video-title="detail?.title ?? ''"
          :author-name="detail?.authorName ?? ''"
          @seek="handleTimestampSeek"
          @loop-line="emit('loopLine', $event)"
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

.detail-topbar.is-zen {
  max-width: 58rem;
  margin: 0 auto .75rem;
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

.watch-grid.is-zen {
  display: grid;
  grid-template-columns: minmax(0, 1fr);
  max-width: 58rem;
  margin: 0 auto;
}

.watch-grid:not(.is-desktop):not(.is-zen) {
  max-width: 48rem;
  margin: 0 auto;
}

.watch-main {
  min-width: 0;
}

.watch-side {
  min-width: 0;
  display: grid;
  gap: 1.25rem;
}

.side-tab-bar {
  display: flex;
  align-items: center;
  gap: 1.35rem;
  border-bottom: 1px solid var(--line);
}

.side-tab {
  position: relative;
  display: inline-flex;
  align-items: center;
  gap: .3rem;
  min-height: 2.5rem;
  padding: .45rem 0;
  border: 0;
  border-radius: 0;
  background: transparent;
  color: var(--muted);
  font-size: .86rem;
  font-weight: 450;
  white-space: nowrap;
  transition: color var(--motion-duration) var(--motion-easing);
}

.side-tab:hover {
  background: transparent;
  color: var(--ink);
}

.side-tab:active:not(:disabled) {
  background: var(--soft);
  opacity: .78;
}

.side-tab.is-active {
  color: var(--ink);
  font-weight: 550;
}

.side-tab::after {
  content: '';
  position: absolute;
  left: 0;
  right: 0;
  bottom: -1px;
  height: 1.5px;
  background: var(--ink);
  transform: scaleX(0);
  transform-origin: center;
  transition: transform var(--motion-duration) var(--motion-easing);
}

.side-tab.is-active::after {
  transform: scaleX(1);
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
  margin: 1.1rem 0 .45rem;
  font-size: 1.22rem;
  line-height: 1.42;
  letter-spacing: -.01em;
  overflow-wrap: anywhere;
}

.detail-title-skeleton {
  margin-top: 1.1rem;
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
  gap: .5rem;
  padding: .45rem 0;
  border-bottom: 1px solid var(--line);
  background: transparent;
  font-size: .8rem;
}

.resume-info {
  display: inline-flex;
  align-items: center;
  gap: .4rem;
  color: var(--muted);
  font-variant-numeric: tabular-nums;
}

.resume-info svg {
  width: .9rem;
  height: .9rem;
  color: var(--muted);
}

.resume-actions {
  display: inline-flex;
  align-items: center;
  gap: .25rem;
}

.resume-btn {
  min-height: 2.5rem;
  padding: .35rem .5rem;
  color: var(--ink);
  font-weight: 550;
  font-size: .8rem;
  text-decoration: underline;
  text-decoration-color: var(--line);
  text-underline-offset: .25em;
}

.resume-btn:hover {
  background: var(--soft);
  text-decoration-color: var(--ink);
}

.resume-btn:active:not(:disabled) {
  background: var(--soft);
  opacity: .78;
}

.resume-dismiss {
  width: 2.5rem;
  min-width: 2.5rem;
  min-height: 2.5rem;
  padding: .45rem;
  color: var(--muted);
}

.resume-dismiss:active:not(:disabled) {
  background: var(--soft);
  opacity: .78;
}

.retry-play-btn {
  margin-top: .5rem;
}

.description {
  margin: 1rem 0 .25rem;
  font-size: .85rem;
}

.description p,
.description-body {
  margin-top: .75rem;
  color: var(--muted);
  white-space: pre-wrap;
  overflow-wrap: anywhere;
  line-height: 1.75;
}

.rich-inline-btn {
  display: inline;
  padding: .1rem .25rem;
  border: 0;
  border-radius: .2rem;
  background: transparent;
  color: var(--ink);
  font: inherit;
  line-height: 1.45;
  text-decoration: underline;
  text-decoration-thickness: 1px;
  text-decoration-color: var(--line);
  text-underline-offset: .22em;
  cursor: pointer;
  transition: background var(--motion-duration) var(--motion-easing),
    text-decoration-color var(--motion-duration) var(--motion-easing),
    opacity var(--motion-duration) var(--motion-easing);
}

.rich-inline-btn.is-timestamp {
  font-size: .92em;
  font-weight: 500;
  font-variant-numeric: tabular-nums;
}

.rich-inline-btn.is-video-ref {
  font-family: ui-monospace, SFMono-Regular, Menlo, Monaco, Consolas, monospace;
  font-size: .88em;
  font-variant-numeric: tabular-nums;
}

.rich-inline-link {
  display: inline;
  color: var(--ink);
  text-decoration: underline;
  text-decoration-thickness: 1px;
  text-decoration-color: var(--line);
  text-underline-offset: .22em;
  overflow-wrap: anywhere;
  border-radius: .15rem;
  transition: background var(--motion-duration) var(--motion-easing),
    text-decoration-color var(--motion-duration) var(--motion-easing),
    opacity var(--motion-duration) var(--motion-easing);
}

.rich-inline-link::after {
  content: ' ↗';
  display: inline-block;
  font-size: .78em;
  color: var(--muted);
  text-decoration: none;
}

.rich-inline-btn:hover,
.rich-inline-link:hover {
  background: var(--soft);
  text-decoration-color: var(--ink);
}

.rich-inline-btn:active,
.rich-inline-link:active {
  background: var(--soft);
  opacity: .72;
}

.rich-inline-btn:focus-visible,
.rich-inline-link:focus-visible {
  outline: 2px solid var(--focus);
  outline-offset: 2px;
}

@media (max-width: 600px), (pointer: coarse) {
  .description-body {
    line-height: 2.05;
  }

  .rich-inline-btn {
    padding: .24rem .35rem;
    margin: 0 .06rem;
  }
}

.mobile-tabs {
  display: grid;
  gap: .85rem;
  margin-top: .75rem;
}

.mobile-tab-bar {
  display: flex;
  align-items: center;
  flex-wrap: nowrap;
  gap: 0;
  width: 100%;
  min-width: 0;
  border-bottom: 1px solid var(--line);
}

.mobile-tab {
  position: relative;
  flex: 1 1 auto;
  display: inline-flex;
  align-items: center;
  justify-content: center;
  gap: .22rem;
  min-width: 0;
  min-height: 2.75rem;
  padding: .5rem .2rem;
  border: 0;
  border-radius: 0;
  background: transparent;
  color: var(--muted);
  font-size: .84rem;
  font-weight: 450;
  white-space: nowrap;
  transition: color var(--motion-duration) var(--motion-easing);
}

.mobile-tab:hover {
  background: transparent;
  color: var(--ink);
}

.mobile-tab:active:not(:disabled) {
  background: var(--soft);
  opacity: .78;
}

.mobile-tab.is-active {
  color: var(--ink);
  font-weight: 550;
}

.mobile-tab::after {
  content: '';
  position: absolute;
  left: .2rem;
  right: .2rem;
  bottom: -1px;
  height: 1.5px;
  background: var(--ink);
  transform: scaleX(0);
  transform-origin: center;
  transition: transform var(--motion-duration) var(--motion-easing);
}

.mobile-tab.is-active::after {
  transform: scaleX(1);
}

.tab-count {
  font-size: .72rem;
  color: var(--muted);
  font-variant-numeric: tabular-nums;
}

.tab-dot {
  width: 4px;
  height: 4px;
  border-radius: 50%;
  background: var(--ink);
  flex-shrink: 0;
}

.mobile-tab-panel {
  min-width: 0;
}

.detail-topbar:not(.is-desktop):not(.is-zen) {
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

  .resume-btn,
  .resume-dismiss {
    min-height: 2.75rem;
  }

  .resume-dismiss {
    width: 2.75rem;
    min-width: 2.75rem;
  }
}
</style>
