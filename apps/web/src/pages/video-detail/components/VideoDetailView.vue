<script setup lang="ts">
import { computed, inject, nextTick, onBeforeUnmount, onMounted, ref, watch } from 'vue'
import { routeLocationKey } from 'vue-router'
import { ArrowLeft, BookOpen, Clock, GlobeLock, Info, Lock, X } from '@lucide/vue'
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
import VideoAiSummaryPanel from '@/pages/video-detail/components/VideoAiSummaryPanel.vue'
import type {
  FavoriteFolderOption,
  VideoAiSummaryState,
  VideoDetailErrorKind,
  VideoDetailViewModel,
} from '@/pages/video-detail/types'
import { useBlocklistStore } from '@/stores/blocklist'
import { useCommentsStore } from '@/stores/comments'
import type { MediaPreview } from '@/stores/media'
import { useQueueStore } from '@/stores/queue'
import { useSettingsStore } from '@/stores/settings'
import { useSubtitlesStore, type SubtitleLoopRange } from '@/stores/subtitles'
import type { PgcSeasonRef, VideoCardModel, VideoRelationModel, VideoSeasonEpisodeModel, VideoStaffMember, VideoStatsModel, VideoTag } from '@/types/app'
import type { CommentSort } from '@/types/comments'
import { usePlayerStore } from '@/stores/player'
import type { QueueItem } from '@/types/queue'
import type { VideoChapter } from '@/types/subtitles'
import { scrollElementIntoClosestSurface } from '@/utils/scrollSurface'

type MobileTabId = 'info' | 'comments' | 'queue' | 'subtitles'
type DesktopSideTabId = 'comments' | 'browse' | 'subtitles'

const props = withDefaults(
  defineProps<{
    videoId: string
    status: 'loading' | 'ready' | 'error'
    detail: VideoDetailViewModel | null
    preview?: MediaPreview | null
    playPending?: string
    playError?: boolean
    playErrorKind?: VideoDetailErrorKind
    playErrorRetryable?: boolean
    loadErrorKind?: VideoDetailErrorKind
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
    tags?: VideoTag[]
    resumePositionMs?: number | null
    resumeLabel?: string
    resumeToast?: string
    activePartId?: string
    focusRpid?: number | null
    focusRootRpid?: number | null
    aiSummary?: VideoAiSummaryState | null
  }>(),
  {
    preview: null,
    playPending: '',
    playError: false,
    playErrorKind: 'network',
    playErrorRetryable: true,
    loadErrorKind: 'network',
    favoritePending: false,
    expanded: false,
    docked: false,
    message: '',
    localCheckedIds: () => [],
    selectedFavoriteNodeId: '',
    tags: () => [],
    resumePositionMs: null,
    resumeLabel: '',
    resumeToast: '',
    activePartId: '',
    focusRpid: null,
    focusRootRpid: null,
    aiSummary: null,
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
  selectPgcSeason: [season: PgcSeasonRef]
  openSpace: [mid: string]
  requestTags: []
  searchTag: [tagName: string]
  relationChange: [relation: VideoRelationModel, stats: VideoStatsModel | null]
  pgcFollowChange: [following: boolean]
  clearFocusComment: []
  toggleAiSummary: [open: boolean]
  retryAiSummary: []
}>()

const blocklistStore = useBlocklistStore()
const commentsStore = useCommentsStore()
const route = inject(routeLocationKey, null)
const queueStore = useQueueStore()
const settingsStore = useSettingsStore()
const subtitlesStore = useSubtitlesStore()
const playerStore = usePlayerStore()

const mediaEntryRef = ref<HTMLElement | null>(null)
const watchMainScrollRef = ref<HTMLElement | null>(null)
const watchSideScrollRef = ref<HTMLElement | null>(null)
const mobileTabPanelRef = ref<HTMLElement | null>(null)
const desktopCommentSectionRef = ref<{ setSort: (sort: CommentSort) => void } | null>(null)
const stageHostRef = ref<HTMLElement | null>(null)
const mobileTab = ref<MobileTabId>('info')
const mobileTabScrollTop = ref<Partial<Record<MobileTabId, number>>>({})
const desktopSideTab = ref<DesktopSideTabId>('comments')
const descriptionOpen = ref(false)
const tagsRequestedForVideo = ref(false)
const brokenStaffAvatars = ref<Record<string, boolean>>({})

const visibleStaff = computed<VideoStaffMember[]>(() => {
  if (!props.detail || props.detail.pgc) return []
  const list = props.detail.staff ?? []
  return list.length > 1 ? list : []
})

function markStaffAvatarBroken(mid: string) {
  if (!mid) return
  brokenStaffAvatars.value = { ...brokenStaffAvatars.value, [mid]: true }
}

function staffInitial(name: string): string {
  return (name.trim()[0] ?? 'U').toUpperCase()
}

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

const filteredRelated = computed(() =>
  props.related.filter((item) => !blocklistStore.isVideoBlocked(item)),
)

const presentation = computed(
  () =>
    props.detail ??
    (props.preview ? { ...props.preview, videoId: props.preview.mediaKey, parts: [] } : null),
)

const isPgcPreview = computed(() => Boolean(props.detail?.pgc?.isPreview))
const commentsDisabled = computed(() => Boolean(props.detail?.pgc && !props.detail.pgc.canInteract))
const commentsDeferLoad = computed(() => /^(?:ep|ss)[1-9]\d*$/i.test(props.videoId.trim()) && !props.detail && props.status === 'loading')

const detailErrorCard = computed(() => {
  switch (props.loadErrorKind) {
    case 'cheese':
      return {
        kind: 'cheese' as const,
        title: 'B 站课堂内容暂不支持站内播放',
        hint: '请在官方客户端查看该课程内容。',
        retryable: false,
      }
    case 'region':
      return {
        kind: 'region' as const,
        title: '当前地区暂无播放版权',
        hint: '当前网络地区暂不支持播放该剧集，可返回浏览其他内容。',
        retryable: false,
      }
    case 'vip':
      return {
        kind: 'vip' as const,
        title: '该剧集为大会员专享，暂无法播放',
        hint: '可在官方客户端查看，或返回浏览其他内容。',
        retryable: false,
      }
    default:
      return {
        kind: 'network' as const,
        title: '视频信息加载失败',
        hint: '请检查网络连接后重试。',
        retryable: true,
      }
  }
})

const streamBlockNotice = computed<{
  kind: VideoDetailErrorKind
  title: string
  hint: string
} | null>(() => {
  if (props.playError && !props.playErrorRetryable) {
    if (props.playErrorKind === 'cheese') {
      return {
        kind: 'cheese',
        title: 'B 站课堂内容暂不支持站内播放',
        hint: '请在官方客户端查看该课程内容。',
      }
    }
    if (props.playErrorKind === 'region') {
      return {
        kind: 'region',
        title: '当前地区暂无播放版权',
        hint: '可切换其他免费分集，或在官方客户端查看。',
      }
    }
    if (props.playErrorKind === 'vip') {
      return {
        kind: 'vip',
        title: '该剧集为大会员专享，暂无法播放',
        hint: '可切换其他免费分集，或在官方客户端查看。',
      }
    }
  }
  const rawPlayerErr =
    playerStore.session?.videoId === props.videoId ? (playerStore.playbackError || '').trim() : ''
  if (!rawPlayerErr) return null
  if (rawPlayerErr.includes('PLAYBACK_CHEESE_UNSUPPORTED') || rawPlayerErr.includes('课堂')) {
    return {
      kind: 'cheese',
      title: 'B 站课堂内容暂不支持站内播放',
      hint: '请在官方客户端查看该课程内容。',
    }
  }
  if (
    rawPlayerErr.includes('PLAYBACK_REGION_RESTRICTED') ||
    rawPlayerErr.includes('PLAYBACK_PGC_GEO_BLOCKED') ||
    rawPlayerErr.includes('地区') ||
    rawPlayerErr.includes('-10403')
  ) {
    return {
      kind: 'region',
      title: '当前地区暂无播放版权',
      hint: '可切换其他免费分集，或在官方客户端查看。',
    }
  }
  if (
    rawPlayerErr.includes('PLAYBACK_PGC_VIP_ONLY') ||
    rawPlayerErr.includes('PLAYBACK_VIP_OR_CHARGING_REQUIRED') ||
    rawPlayerErr.includes('大会员')
  ) {
    return {
      kind: 'vip',
      title: '该剧集为大会员专享，暂无法播放',
      hint: '可切换其他免费分集，或在官方客户端查看。',
    }
  }
  return null
})

const hasCommentFocus = computed(() => Boolean(props.focusRpid || props.focusRootRpid))
const showComments = computed(() => settingsStore.showComments || hasCommentFocus.value)
const showRelated = computed(() => settingsStore.showRelated)
const showSubtitles = computed(() => settingsStore.showSubtitles)
const showResumePrompt = computed(
  () => !settingsStore.settings.resumePlayback || settingsStore.showResumePrompt,
)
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
const isMediaLive = computed(() =>
  Boolean(
    props.docked &&
      playerStore.session?.videoId === props.videoId &&
      playerStore.session.playing,
  ),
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
  if (props.detail?.pgc?.epId && id.toLowerCase() === `ep${props.detail.pgc.epId}`) return
  emit('openVideoRef', id)
}

const visibleTags = computed<VideoTag[]>(() => {
  const seen = new Set<string>()
  const result: VideoTag[] = []
  for (const tag of props.tags ?? []) {
    const name = tag?.tagName?.trim() ?? ''
    if (!name) continue
    const key = name.toLowerCase()
    if (seen.has(key)) continue
    seen.add(key)
    result.push({ tagId: tag.tagId, tagName: name })
    if (result.length >= 12) break
  }
  return result
})

const hasDescriptionAccordion = computed(() => Boolean(props.detail))
const descriptionSummaryLabel = computed(() => {
  if (descriptionOpen.value) return '简介'
  const raw = props.detail?.description?.replace(/\s+/g, ' ').trim() ?? ''
  if (!raw) return '简介'
  return raw.length > 56 ? `${raw.slice(0, 56)}…` : raw
})
const activeCommentSort = computed<CommentSort>(
  () => commentsStore.byVideo[props.videoId]?.sort ?? 'hot',
)
function selectDesktopCommentSort(sort: CommentSort) {
  desktopCommentSectionRef.value?.setSort(sort)
}

function handleDescriptionToggle(open: boolean) {
  descriptionOpen.value = Boolean(open)
  if (descriptionOpen.value && !tagsRequestedForVideo.value) {
    tagsRequestedForVideo.value = true
    emit('requestTags')
  }
}

const isMultipart = computed(() => (props.detail?.parts.length ?? 0) > 1)
const activePartNumber = computed(() => {
  const parts = props.detail?.parts ?? []
  if (!parts.length || !props.activePartId) return 1
  const idx = parts.findIndex((part) => part.partId === props.activePartId)
  return idx >= 0 ? idx + 1 : 1
})
const hasSeason = computed(() =>
  Boolean(
    (props.detail?.season && props.detail.season.sections.some((section) => section.episodes.length > 0))
    || (props.detail?.pgc && (props.detail.pgc.seasons?.length ?? 0) > 1),
  ),
)
const hasPartsOrQueue = computed(
  () => hasChapters.value || hasSeason.value || isMultipart.value || queueStore.items.length > 0,
)
const hasDesktopBrowseContent = computed(() => showRelated.value || hasPartsOrQueue.value)
const hasDesktopSide = computed(
  () => showComments.value || showSubtitles.value || hasDesktopBrowseContent.value,
)
const isZenDesktop = computed(() => isDesktop.value && !hasDesktopSide.value)

const commentTotal = computed(
  () => commentsStore.byVideo[props.videoId]?.total ?? props.detail?.stats?.reply ?? 0,
)

function resolveDefaultDesktopTab(): DesktopSideTabId {
  if (showComments.value) return 'comments'
  if (hasDesktopBrowseContent.value) return 'browse'
  return 'subtitles'
}

const queueTabLabel = computed(() => {
  if (hasChapters.value && !hasSeason.value && !isMultipart.value) return '章节'
  if (hasSeason.value && !isMultipart.value) return props.detail?.pgc ? '选集' : '合集'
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

function getWatchScrollContainer(): HTMLElement | null {
  if (!isDesktop.value) {
    return mobileTabPanelRef.value
  }
  return watchMainScrollRef.value
}

function selectMobileTab(nextTab: MobileTabId) {
  if (nextTab === mobileTab.value) return
  const prevTab = mobileTab.value
  const scroller = getWatchScrollContainer()
  if (!isDesktop.value && scroller) {
    mobileTabScrollTop.value[prevTab] = scroller.scrollTop
  }
  mobileTab.value = nextTab
  if (!isDesktop.value && scroller) {
    const saved = mobileTabScrollTop.value[nextTab] ?? 0
    void nextTick(() => {
      const target = getWatchScrollContainer()
      if (!target) return
      const maxScroll = Math.max(0, target.scrollHeight - target.clientHeight)
      target.scrollTop = Math.max(0, Math.min(saved, maxScroll))
    })
  }
}

watch(
  mobileTabs,
  (tabs) => {
    if (!tabs.some((tab) => tab.value === mobileTab.value)) {
      mobileTab.value = 'info'
    }
  },
  { immediate: true },
)

const desktopSideTabs = computed<
  Array<{ value: DesktopSideTabId; label: string; countLabel?: string; dot?: boolean }>
>(() => {
  const tabs: Array<{ value: DesktopSideTabId; label: string; countLabel?: string; dot?: boolean }> = []
  if (showComments.value) {
    tabs.push({
      value: 'comments',
      label: '评论',
      countLabel: commentTotal.value > 0 ? formatCompactTabCount(commentTotal.value) : '',
    })
  }
  if (hasDesktopBrowseContent.value) {
    tabs.push({
      value: 'browse',
      label: !showRelated.value
        ? '选集'
        : hasPartsOrQueue.value
          ? '相关与选集'
          : '相关',
    })
  }
  if (showSubtitles.value) {
    tabs.push({
      value: 'subtitles',
      label: '字幕',
      dot: hasSubtitleTracks.value,
    })
  }
  return tabs
})

const showDesktopSideTabs = computed(() => desktopSideTabs.value.length > 1)

watch(
  desktopSideTabs,
  (tabs) => {
    if (tabs.length === 0) return
    if (!tabs.some((tab) => tab.value === desktopSideTab.value)) {
      desktopSideTab.value = tabs[0]!.value
    }
  },
  { immediate: true },
)

function applyTabQuery(tabValue: unknown, shouldScroll = true) {
  const raw = Array.isArray(tabValue) ? tabValue[0] : tabValue
  const wantComments = (raw === 'comments' || hasCommentFocus.value) && showComments.value
  if (!wantComments) return
  desktopSideTab.value = 'comments'
  mobileTab.value = 'comments'
  if (!shouldScroll || hasCommentFocus.value) return
  void nextTick(() => {
    if (typeof document === 'undefined') return
    const commentEl = document.querySelector<HTMLElement>('.detail-page .comment-section')
    if (!commentEl) return
    scrollElementIntoClosestSurface(commentEl, { block: 'start', behavior: 'smooth' })
  })
}

watch(
  () => props.videoId,
  () => {
    const rawTab = route?.query?.tab
    const wantComments =
      ((Array.isArray(rawTab) ? rawTab[0] : rawTab) === 'comments' || hasCommentFocus.value) &&
      showComments.value
    mobileTabScrollTop.value = {}
    mobileTab.value = wantComments ? 'comments' : 'info'
    desktopSideTab.value = wantComments ? 'comments' : resolveDefaultDesktopTab()
    descriptionOpen.value = false
    tagsRequestedForVideo.value = false
    brokenStaffAvatars.value = {}
    if (watchMainScrollRef.value) watchMainScrollRef.value.scrollTop = 0
    if (watchSideScrollRef.value) watchSideScrollRef.value.scrollTop = 0
    if (mobileTabPanelRef.value) mobileTabPanelRef.value.scrollTop = 0
  },
)

if (route) {
  watch(
    () => route.query.tab,
    (tabValue) => applyTabQuery(tabValue, true),
    { immediate: true },
  )
}

watch(
  hasCommentFocus,
  (focused) => {
    if (focused && showComments.value) {
      desktopSideTab.value = 'comments'
      mobileTab.value = 'comments'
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
    scrollElementIntoClosestSurface(el, { block: 'nearest', behavior: 'smooth' })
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

    <div v-if="status === 'error'" class="detail-error-scroll" data-scroll-surface="y">
      <div class="detail-error-card" role="alert" data-testid="detail-error-card">
        <div class="detail-error-icon" aria-hidden="true">
          <BookOpen v-if="detailErrorCard.kind === 'cheese'" />
          <GlobeLock v-else-if="detailErrorCard.kind === 'region'" />
          <Lock v-else-if="detailErrorCard.kind === 'vip'" />
          <Info v-else />
        </div>
        <p class="detail-error-title">{{ detailErrorCard.title }}</p>
        <p class="detail-error-hint">{{ detailErrorCard.hint }}</p>
        <div class="detail-error-actions">
          <UiButton v-if="detailErrorCard.retryable" class="detail-error-btn" @click="emit('retry')">重试</UiButton>
          <UiButton v-else class="detail-error-btn" @click="emit('back')">返回上一页</UiButton>
        </div>
      </div>
    </div>

    <div
      v-else
      class="watch-grid"
      :class="{ 'is-desktop': isDesktop && hasDesktopSide, 'is-zen': isZenDesktop }"
    >
      <div class="watch-main">
        <div class="media-sticky-shell">
        <div
          ref="mediaEntryRef"
          class="media-entry"
          :data-media-key="props.videoId"
          data-media-kind="detail"
          :data-media-live="isMediaLive ? 'true' : undefined"
        >
          <MediaCover
            v-if="presentation"
            class="cover"
            presentation="detail"
            media-key=""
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
          <Transition name="resume-toast-fade">
            <div
              v-if="resumeToast && !streamBlockNotice && !expanded"
              class="stage-resume-toast"
              role="status"
              aria-live="polite"
              data-testid="cloud-resume-toast"
            >
              {{ resumeToast }}
            </div>
          </Transition>
          <div
            v-if="streamBlockNotice"
            class="stage-error-overlay"
            role="alert"
            data-testid="pgc-stream-error"
          >
            <div class="stage-error-card">
              <span class="stage-error-icon" aria-hidden="true">
                <BookOpen v-if="streamBlockNotice.kind === 'cheese'" />
                <GlobeLock v-else-if="streamBlockNotice.kind === 'region'" />
                <Lock v-else />
              </span>
              <p class="stage-error-title">{{ streamBlockNotice.title }}</p>
              <p class="stage-error-hint">{{ streamBlockNotice.hint }}</p>
            </div>
          </div>
        </div>
        </div>

        <div
          v-if="isDesktop"
          ref="watchMainScrollRef"
          class="watch-main-scroll"
          data-scroll-surface="y"
          data-testid="watch-main-scroll"
        >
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
              :pgc="detail.pgc ?? null"
              :already-favorite="alreadyFavorite"
              @open-favorite="emit('openFavorite')"
              @add-queue="emit('addQueue')"
              @open-space="emit('openSpace', $event)"
              @relation-change="(rel, stats) => emit('relationChange', rel, stats)"
              @pgc-follow-change="emit('pgcFollowChange', $event)"
            />

            <div
              v-if="visibleStaff.length > 1"
              class="video-staff-strip"
              role="list"
              aria-label="创作团队"
              data-testid="video-staff-strip"
              data-scroll-surface="x"
              data-no-pull-refresh="true"
            >
              <button
                v-for="member in visibleStaff"
                :key="`${member.mid}-${member.title}`"
                type="button"
                role="listitem"
                class="staff-chip"
                data-testid="video-staff-item"
                :aria-label="`查看 ${member.title || '成员'} ${member.name} 的空间`"
                @click="emit('openSpace', member.mid)"
              >
                <span class="staff-avatar" aria-hidden="true">
                  <img
                    v-if="member.avatarUrl && !brokenStaffAvatars[member.mid]"
                    :src="member.avatarUrl"
                    alt=""
                    loading="lazy"
                    decoding="async"
                    @error="markStaffAvatarBroken(member.mid)"
                  />
                  <span v-else class="staff-initial">{{ staffInitial(member.name) }}</span>
                </span>
                <span class="staff-meta">
                  <span class="staff-name">{{ member.name }}</span>
                  <span v-if="member.title" class="staff-role">{{ member.title }}</span>
                </span>
              </button>
            </div>

            <div
              v-if="isPgcPreview"
              class="pgc-trial-banner"
              role="status"
              data-testid="pgc-trial-banner"
            >
              <span class="pgc-trial-info">
                <Info aria-hidden="true" />
                <span>大会员专享，当前试看前段</span>
              </span>
            </div>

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

          <template v-if="!streamBlockNotice">
            <p v-if="message" class="message error" role="alert">{{ message }}</p>
            <UiButton
              v-if="playError && playErrorRetryable"
              class="text-button retry-play-btn"
              :loading="!!playPending"
              @click="emit('retryPlay')"
            >
              重试播放
            </UiButton>
          </template>

          <UiSkeleton v-if="status === 'loading'" class="detail-content-skeleton" :lines="4" />
          <UiAccordion
            v-else-if="hasDescriptionAccordion"
            class="description"
            :label="descriptionSummaryLabel"
            :open="descriptionOpen"
            @toggle="handleDescriptionToggle"
          >
            <div class="description-panel">
              <p v-if="detail?.description" class="description-body" data-testid="description-body">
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
              <div
                v-if="descriptionOpen && visibleTags.length > 0"
                class="video-tags"
                :class="{ 'is-solo': !detail?.description }"
                data-testid="video-tags"
              >
                <button
                  v-for="tag in visibleTags"
                  :key="`${tag.tagId}-${tag.tagName}`"
                  type="button"
                  class="video-tag-link"
                  :aria-label="`搜索标签 ${tag.tagName}`"
                  @click="emit('searchTag', tag.tagName)"
                >
                  <span class="video-tag-hash" aria-hidden="true">#</span>
                  <span class="video-tag-text">{{ tag.tagName }}</span>
                </button>
              </div>
            </div>
          </UiAccordion>
          <VideoAiSummaryPanel
            v-if="status !== 'loading' && aiSummary?.visible"
            :open="aiSummary.open"
            :status="aiSummary.status"
            :data="aiSummary.data"
            :error-message="aiSummary.errorMessage"
            @toggle="emit('toggleAiSummary', $event)"
            @retry="emit('retryAiSummary')"
            @seek="handleTimestampSeek"
          />
        </div>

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
              @click="selectMobileTab(tab.value)"
            >
              <span>{{ tab.label }}</span>
              <span v-if="tab.countLabel" class="tab-count">{{ tab.countLabel }}</span>
              <span v-if="tab.dot" class="tab-dot" aria-hidden="true" />
            </button>
          </div>

          <div
            ref="mobileTabPanelRef"
            class="mobile-tab-panel"
            data-scroll-surface="y"
            data-testid="mobile-tab-panel"
          >
            <template v-if="mobileTab === 'info'">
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
                  :pgc="detail.pgc ?? null"
                  :already-favorite="alreadyFavorite"
                  @open-favorite="emit('openFavorite')"
                  @add-queue="emit('addQueue')"
                  @open-space="emit('openSpace', $event)"
                  @relation-change="(rel, stats) => emit('relationChange', rel, stats)"
                  @pgc-follow-change="emit('pgcFollowChange', $event)"
                />

                <div
                  v-if="visibleStaff.length > 1"
                  class="video-staff-strip"
                  role="list"
                  aria-label="创作团队"
                  data-testid="video-staff-strip"
                  data-scroll-surface="x"
                  data-no-pull-refresh="true"
                >
                  <button
                    v-for="member in visibleStaff"
                    :key="`${member.mid}-${member.title}`"
                    type="button"
                    role="listitem"
                    class="staff-chip"
                    data-testid="video-staff-item"
                    :aria-label="`查看 ${member.title || '成员'} ${member.name} 的空间`"
                    @click="emit('openSpace', member.mid)"
                  >
                    <span class="staff-avatar" aria-hidden="true">
                      <img
                        v-if="member.avatarUrl && !brokenStaffAvatars[member.mid]"
                        :src="member.avatarUrl"
                        alt=""
                        loading="lazy"
                        decoding="async"
                        @error="markStaffAvatarBroken(member.mid)"
                      />
                      <span v-else class="staff-initial">{{ staffInitial(member.name) }}</span>
                    </span>
                    <span class="staff-meta">
                      <span class="staff-name">{{ member.name }}</span>
                      <span v-if="member.title" class="staff-role">{{ member.title }}</span>
                    </span>
                  </button>
                </div>

                <div
                  v-if="isPgcPreview"
                  class="pgc-trial-banner"
                  role="status"
                  data-testid="pgc-trial-banner"
                >
                  <span class="pgc-trial-info">
                    <Info aria-hidden="true" />
                    <span>大会员专享，当前试看前段</span>
                  </span>
                </div>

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

              <template v-if="!streamBlockNotice">
                <p v-if="message" class="message error" role="alert">{{ message }}</p>
                <UiButton
                  v-if="playError && playErrorRetryable"
                  class="text-button retry-play-btn"
                  :loading="!!playPending"
                  @click="emit('retryPlay')"
                >
                  重试播放
                </UiButton>
              </template>

              <UiSkeleton v-if="status === 'loading'" class="detail-content-skeleton" :lines="3" />
              <UiAccordion
                v-else-if="hasDescriptionAccordion"
                class="description"
                :label="descriptionSummaryLabel"
                :open="descriptionOpen"
                @toggle="handleDescriptionToggle"
              >
                <div class="description-panel">
                  <p v-if="detail?.description" class="description-body" data-testid="description-body">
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
                  <div
                    v-if="descriptionOpen && visibleTags.length > 0"
                    class="video-tags"
                    :class="{ 'is-solo': !detail?.description }"
                    data-testid="video-tags"
                  >
                    <button
                      v-for="tag in visibleTags"
                      :key="`${tag.tagId}-${tag.tagName}`"
                      type="button"
                      class="video-tag-link"
                      :aria-label="`搜索标签 ${tag.tagName}`"
                      @click="emit('searchTag', tag.tagName)"
                    >
                      <span class="video-tag-hash" aria-hidden="true">#</span>
                      <span class="video-tag-text">{{ tag.tagName }}</span>
                    </button>
                  </div>
                </div>
              </UiAccordion>

              <VideoAiSummaryPanel
                v-if="status !== 'loading' && aiSummary?.visible"
                :open="aiSummary.open"
                :status="aiSummary.status"
                :data="aiSummary.data"
                :error-message="aiSummary.errorMessage"
                @toggle="emit('toggleAiSummary', $event)"
                @retry="emit('retryAiSummary')"
                @seek="handleTimestampSeek"
              />

              <RelatedVideosList
                v-if="showRelated"
                :items="filteredRelated"
                :status="relatedStatus"
                @retry="emit('retryRelated')"
                @open-video="emit('openVideo', $event)"
                @open-space="emit('openSpace', $event)"
              />
            </template>

            <CommentSection
              v-else-if="mobileTab === 'comments' && showComments"
              :video-id="videoId"
              :aid="detail?.aid ?? null"
              :author-mid="detail?.authorId ?? null"
              :focus-rpid="focusRpid"
              :focus-root-rpid="focusRootRpid"
              :force-show="hasCommentFocus"
              :hide-heading="showMobileTabBar"
              :comments-disabled="commentsDisabled"
              :defer-load="commentsDeferLoad"
              @seek="handleTimestampSeek"
              @dismiss-focus="emit('clearFocusComment')"
            />

            <WatchQueuePanel
              v-else-if="mobileTab === 'queue' && hasPartsOrQueue"
              :video-id="videoId"
              :parts="detail?.parts ?? []"
              :season="detail?.season ?? null"
              :active-pgc-ep-id="detail?.pgc?.epId ?? null"
              :is-pgc="Boolean(detail?.pgc)"
              :pgc-seasons="detail?.pgc?.seasons ?? []"
              :active-pgc-season-id="detail?.pgc?.seasonId ?? null"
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
              @select-pgc-season="emit('selectPgcSeason', $event)"
              @seek="handleTimestampSeek"
              @toggle-chapter-loop="handleToggleChapterLoop"
            />

            <SubtitleLyricsPanel
              v-else-if="mobileTab === 'subtitles' && showSubtitles"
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
        aria-label="评论、播放列表、相关推荐与字幕"
      >
        <div v-if="showDesktopSideTabs" class="watch-side-header">
          <div
            class="side-tab-bar"
            role="tablist"
            aria-label="右侧栏切换"
            data-scroll-surface="x"
          >
            <button
              v-for="tab in desktopSideTabs"
              :key="tab.value"
              type="button"
              role="tab"
              class="side-tab"
              :class="{ 'is-active': desktopSideTab === tab.value }"
              :aria-selected="desktopSideTab === tab.value"
              @click="desktopSideTab = tab.value"
            >
              <span>{{ tab.label }}</span>
              <span v-if="tab.countLabel" class="tab-count">{{ tab.countLabel }}</span>
              <span v-if="tab.dot" class="tab-dot" aria-hidden="true" />
            </button>
          </div>

          <div
            v-if="desktopSideTab === 'comments' && showComments && !commentsDisabled"
            class="rail-comment-sort"
            role="group"
            aria-label="评论排序"
          >
            <button
              type="button"
              class="rail-sort-btn"
              :class="{ 'is-active': activeCommentSort === 'hot' }"
              :aria-pressed="activeCommentSort === 'hot'"
              @click="selectDesktopCommentSort('hot')"
            >
              按热度
            </button>
            <span class="rail-sort-sep" aria-hidden="true">/</span>
            <button
              type="button"
              class="rail-sort-btn"
              :class="{ 'is-active': activeCommentSort === 'time' }"
              :aria-pressed="activeCommentSort === 'time'"
              @click="selectDesktopCommentSort('time')"
            >
              按时间
            </button>
          </div>
        </div>

        <div
          ref="watchSideScrollRef"
          class="watch-side-scroll"
          data-scroll-surface="y"
          data-testid="watch-side-scroll"
        >
          <CommentSection
            v-if="desktopSideTab === 'comments' && showComments"
            ref="desktopCommentSectionRef"
            :video-id="videoId"
            :aid="detail?.aid ?? null"
            :author-mid="detail?.authorId ?? null"
            :focus-rpid="focusRpid"
            :focus-root-rpid="focusRootRpid"
            :force-show="hasCommentFocus"
            :hide-heading="showDesktopSideTabs"
            :hide-sort="showDesktopSideTabs"
            :comments-disabled="commentsDisabled"
            :defer-load="commentsDeferLoad"
            @seek="handleTimestampSeek"
            @dismiss-focus="emit('clearFocusComment')"
          />

          <template v-else-if="desktopSideTab === 'browse' && hasDesktopBrowseContent">
            <WatchQueuePanel
              v-if="detail && hasPartsOrQueue"
              :video-id="videoId"
              :parts="detail.parts"
              :season="detail.season ?? null"
              :active-pgc-ep-id="detail.pgc?.epId ?? null"
              :is-pgc="Boolean(detail.pgc)"
              :pgc-seasons="detail.pgc?.seasons ?? []"
              :active-pgc-season-id="detail.pgc?.seasonId ?? null"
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
              @select-pgc-season="emit('selectPgcSeason', $event)"
              @seek="handleTimestampSeek"
              @toggle-chapter-loop="handleToggleChapterLoop"
            />

            <RelatedVideosList
              v-if="showRelated"
              :items="filteredRelated"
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
        </div>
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
  flex: 1;
  height: 100%;
  min-height: 0;
  display: flex;
  flex-direction: column;
  overflow: clip;
  overflow-clip-margin: 10px;
}

/* ── Pinned Top Back Bar (Always visible, never occluded) ─────────── */
.detail-topbar {
  display: flex;
  align-items: center;
  flex-shrink: 0;
  position: relative;
  z-index: var(--z-page-chrome, 25);
  width: 100%;
  min-height: 2rem;
  margin-bottom: .5rem;
}

.detail-topbar.is-zen {
  max-width: 58rem;
  margin: 0 auto .5rem;
}

.back {
  min-height: 2rem;
  padding: .25rem .65rem .25rem .4rem;
  margin: 0 0 0 -.4rem;
  border-radius: var(--radius-pill, 999px);
  color: var(--muted);
  font-size: var(--text-meta, .8125rem);
  font-weight: 450;
}

.back:hover:not(:disabled) {
  background: var(--surface-2);
  color: var(--ink);
}

.back svg {
  width: 1rem;
  height: 1rem;
  flex-shrink: 0;
}

.detail-error-scroll {
  flex: 1;
  min-height: 0;
  overflow-y: auto;
  overflow-x: clip;
  overscroll-behavior: contain;
}

.watch-grid {
  width: 100%;
  flex: 1;
  min-height: 0;
  overflow: clip;
  overflow-clip-margin: 10px;
}

.watch-grid.is-desktop {
  display: grid;
  grid-template-columns: minmax(0, 1fr) 23.5rem;
  grid-template-rows: minmax(0, 1fr);
  gap: 1.5rem;
  align-items: stretch;
}

@media (min-width: 1360px) {
  .watch-grid.is-desktop {
    grid-template-columns: minmax(0, 1fr) 25rem;
  }
}

.watch-grid.is-zen {
  display: grid;
  grid-template-columns: minmax(0, 1fr);
  grid-template-rows: minmax(0, 1fr);
  max-width: 58rem;
  margin: 0 auto;
  align-items: stretch;
}

.watch-grid:not(.is-desktop):not(.is-zen) {
  display: flex;
  flex-direction: column;
  max-width: 48rem;
  margin: 0 auto;
}

.watch-main {
  flex: 1;
  height: 100%;
  min-width: 0;
  min-height: 0;
  display: flex;
  flex-direction: column;
  overflow: clip;
  overflow-clip-margin: 4px;
}

.watch-main-scroll {
  flex: 1;
  min-height: 0;
  min-width: 0;
  overflow-y: auto;
  overflow-x: clip;
  overscroll-behavior: contain;
  padding: 0.75rem 0.25rem 1.5rem 0;
}

/* ── Elevated Surface-1 Right Rail Panel (Zero backdrop-filter) ────── */
.watch-side {
  position: relative;
  min-width: 0;
  height: 100%;
  min-height: 0;
  display: flex;
  flex-direction: column;
  overflow: clip;
  border: 1px solid var(--border-subtle);
  border-radius: var(--radius-lg, 16px);
  background: var(--surface-1);
  box-shadow: var(--shadow-sm);
}

.watch-side-header {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: .5rem;
  min-height: 3.125rem;
  padding: .45rem .875rem;
  border-bottom: 1px solid var(--border-subtle);
  flex-shrink: 0;
}

.side-tab-bar {
  display: flex;
  align-items: center;
  gap: .25rem;
  min-width: 0;
  flex-shrink: 1;
  overflow-x: auto;
  overflow-y: clip;
  overscroll-behavior-x: contain;
  scrollbar-width: none;
}

.side-tab-bar::-webkit-scrollbar {
  display: none;
}

.side-tab {
  position: relative;
  display: inline-flex;
  align-items: center;
  gap: .3rem;
  min-height: 2rem;
  padding: .32rem .75rem;
  border: 0;
  border-radius: var(--radius-pill, 999px);
  background: transparent;
  color: var(--muted);
  font-size: var(--text-meta, .8125rem);
  font-weight: 500;
  white-space: nowrap;
  cursor: pointer;
  transition:
    color var(--motion-duration) var(--motion-easing),
    background var(--motion-duration) var(--motion-easing);
}

.side-tab:hover {
  background: var(--surface-2);
  color: var(--ink);
}

.side-tab:active:not(:disabled) {
  opacity: .76;
}

.side-tab.is-active {
  background: var(--surface-2);
  color: var(--ink);
  font-weight: 600;
}

.rail-comment-sort {
  display: inline-flex;
  align-items: center;
  gap: .15rem;
  flex-shrink: 0;
}

.rail-sort-btn {
  display: inline-flex;
  align-items: center;
  min-height: 1.875rem;
  padding: .2rem .32rem;
  border: 0;
  border-radius: var(--radius-xs, 6px);
  background: transparent;
  color: var(--muted);
  font: inherit;
  font-size: .78rem;
  font-weight: 450;
  white-space: nowrap;
  cursor: pointer;
  transition:
    color var(--motion-duration) var(--motion-easing),
    background var(--motion-duration) var(--motion-easing);
}

.rail-sort-btn:hover {
  background: var(--surface-2);
  color: var(--ink);
}

.rail-sort-btn.is-active {
  color: var(--ink);
  font-weight: 600;
}

.rail-sort-sep {
  font-size: .74rem;
  color: var(--ink-tertiary);
  user-select: none;
}

.watch-side-scroll {
  flex: 1;
  min-height: 0;
  overflow-y: auto;
  overflow-x: clip;
  overscroll-behavior: contain;
  padding: .85rem .875rem 1rem;
  display: flex;
  flex-direction: column;
  gap: 1rem;
}

.watch-side-scroll > :deep(.comment-section),
.mobile-tab-panel > :deep(.comment-section) {
  margin-top: 0;
}

/* ── Pinned Player Stage (PRESERVED for mediaTransition.ts) ───────── */
.media-sticky-shell {
  position: relative;
  flex-shrink: 0;
  z-index: var(--z-sticky-media, 10);
  width: 100%;
}

.media-entry {
  position: relative;
  display: flow-root;
  width: 100%;
  aspect-ratio: 16 / 9;
  max-height: clamp(12rem, 54svh, 36rem);
  overflow: clip;
  border-radius: var(--radius-md, 12px);
  background: #000;
  box-shadow: 0 0 0 1px var(--border-inner);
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
  border-radius: var(--radius-md, 12px);
  background: var(--surface-2);
}

.video-title {
  margin: .9rem 0 .35rem;
  font-size: var(--text-title, 1.25rem);
  font-weight: 600;
  line-height: 1.38;
  letter-spacing: -.015em;
  color: var(--ink);
  overflow-wrap: anywhere;
}

.watch-main-scroll > .video-title,
.mobile-tab-panel > .video-title {
  margin-top: 0;
}

.detail-title-skeleton {
  margin-top: .9rem;
}

.watch-main-scroll > .detail-title-skeleton,
.mobile-tab-panel > .detail-title-skeleton {
  margin-top: 0;
}

.detail-loading-meta {
  display: grid;
  gap: .75rem;
  margin-top: .5rem;
}

.uploader-preview {
  font-size: var(--text-meta, .8125rem);
  color: var(--muted);
}

.detail-interact-skeleton {
  margin-top: .25rem;
}

.detail-content-skeleton {
  margin: 1rem 0;
}

/* ── PGC Restrained Trial Banner & Honest Error States (v3.0) ─────── */
.video-staff-strip {
  display: flex;
  align-items: center;
  gap: 0.5rem;
  margin: 0.65rem 0 0;
  min-width: 0;
  max-width: 100%;
  overflow-x: auto;
  overflow-y: clip;
  overscroll-behavior-x: contain;
  scrollbar-width: none;
  padding: 0.1rem 1.5rem 0.1rem 0;
  -webkit-mask-image: linear-gradient(to right, #000 0%, #000 calc(100% - 1.5rem), transparent 100%);
  mask-image: linear-gradient(to right, #000 0%, #000 calc(100% - 1.5rem), transparent 100%);
}

.video-staff-strip::-webkit-scrollbar {
  display: none;
}

.staff-chip {
  display: inline-flex;
  align-items: center;
  gap: 0.45rem;
  flex: 0 0 auto;
  min-height: 2.5rem;
  padding: 0.25rem 0.7rem 0.25rem 0.35rem;
  border-radius: var(--radius-pill, 999px);
  border: 1px solid var(--border-subtle);
  background: var(--surface-1);
  box-shadow: var(--shadow-sm);
  color: inherit;
  cursor: pointer;
  transition:
    background var(--motion-duration) var(--motion-easing),
    border-color var(--motion-duration) var(--motion-easing),
    opacity var(--motion-duration) var(--motion-easing);
}

.staff-chip:hover {
  background: var(--surface-2);
  border-color: var(--border-strong);
}

.staff-chip:active {
  opacity: 0.8;
}

.staff-chip:focus-visible {
  outline: 2px solid var(--focus);
  outline-offset: 2px;
}

.staff-avatar {
  display: grid;
  place-items: center;
  width: 1.625rem;
  height: 1.625rem;
  border-radius: 50%;
  overflow: hidden;
  background: var(--surface-2);
  box-shadow: inset 0 0 0 1px var(--border-inner);
  flex-shrink: 0;
}

.staff-avatar img {
  display: block;
  width: 100%;
  height: 100%;
  object-fit: cover;
}

.staff-initial {
  font-size: 0.72rem;
  font-weight: 600;
  color: var(--muted);
  line-height: 1;
}

.staff-meta {
  display: grid;
  gap: 0.04rem;
  text-align: left;
  min-width: 0;
}

.staff-name {
  font-size: 0.78rem;
  font-weight: 550;
  line-height: 1.25;
  color: var(--ink);
  max-width: 6.5rem;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.staff-role {
  font-size: 0.68rem;
  font-weight: 450;
  line-height: 1.2;
  color: var(--muted);
  max-width: 6.5rem;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

@media (max-width: 600px), (pointer: coarse) {
  .staff-chip {
    min-height: 2.75rem;
  }
}

.pgc-trial-banner {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: .75rem;
  margin-top: .65rem;
  padding: .55rem .9rem;
  border-radius: var(--radius-md, 12px);
  background: var(--surface-1);
  border: 1px solid var(--border-subtle);
  box-shadow: var(--shadow-sm);
  font-size: var(--text-meta, .8125rem);
  line-height: 1.45;
  color: var(--ink-secondary);
}

.pgc-trial-info {
  display: inline-flex;
  align-items: center;
  gap: .5rem;
  min-width: 0;
  font-variant-numeric: tabular-nums;
}

.pgc-trial-info svg {
  width: .95rem;
  height: .95rem;
  color: var(--muted);
  flex-shrink: 0;
}

.stage-resume-toast {
  position: absolute;
  top: .75rem;
  left: 50%;
  z-index: 3;
  transform: translateX(-50%);
  max-width: calc(100% - 1.5rem);
  padding: .35rem .85rem;
  border: 1px solid rgba(255, 255, 255, 0.12);
  border-radius: var(--radius-pill, 999px);
  background: rgba(22, 23, 28, 0.88);
  color: #F2F3F5;
  font-size: var(--text-micro, .75rem);
  font-weight: 500;
  font-variant-numeric: tabular-nums;
  line-height: 1.35;
  white-space: nowrap;
  overflow: hidden;
  text-overflow: ellipsis;
  pointer-events: none;
}

.resume-toast-fade-enter-active,
.resume-toast-fade-leave-active {
  transition: opacity var(--motion-duration, 180ms) var(--motion-easing, ease);
}

.resume-toast-fade-enter-from,
.resume-toast-fade-leave-to {
  opacity: 0;
}

@media (prefers-reduced-motion: reduce) {
  .resume-toast-fade-enter-active,
  .resume-toast-fade-leave-active {
    transition: none;
  }
}

.stage-error-overlay {
  position: absolute;
  inset: 0;
  z-index: 4;
  display: grid;
  place-items: center;
  padding: 1.25rem;
  background: rgba(14, 15, 18, 0.88);
  text-align: center;
}

.stage-error-card {
  display: grid;
  justify-items: center;
  gap: .38rem;
  max-width: 24rem;
}

.stage-error-icon {
  display: inline-flex;
  align-items: center;
  justify-content: center;
  color: rgba(242, 243, 245, 0.68);
  margin-bottom: .15rem;
}

.stage-error-icon svg {
  width: 1.85rem;
  height: 1.85rem;
}

.stage-error-title {
  margin: 0;
  font-size: .9375rem;
  font-weight: 600;
  color: #F2F3F5;
  line-height: 1.4;
}

.stage-error-hint {
  margin: 0;
  font-size: var(--text-meta, .8125rem);
  color: rgba(242, 243, 245, 0.68);
  line-height: 1.5;
}

@media (max-width: 480px) {
  .stage-error-overlay {
    padding: .75rem;
  }

  .stage-error-icon svg {
    width: 1.5rem;
    height: 1.5rem;
  }

  .stage-error-title {
    font-size: var(--text-body, .875rem);
  }

  .stage-error-hint {
    font-size: var(--text-micro, .75rem);
  }
}

.detail-error-card {
  display: grid;
  justify-items: center;
  text-align: center;
  gap: .5rem;
  max-width: 28rem;
  margin: 2.5rem auto;
  padding: 2rem 1.5rem;
  border-radius: var(--radius-lg, 16px);
  background: var(--surface-1);
  border: 1px solid var(--border-subtle);
  box-shadow: var(--shadow-sm);
}

.detail-error-icon {
  display: inline-flex;
  align-items: center;
  justify-content: center;
  color: var(--muted);
  margin-bottom: .25rem;
}

.detail-error-icon svg {
  width: 2rem;
  height: 2rem;
}

.detail-error-title {
  margin: 0;
  font-size: .9375rem;
  font-weight: 600;
  color: var(--ink);
  line-height: 1.45;
}

.detail-error-hint {
  margin: 0;
  font-size: var(--text-meta, .8125rem);
  color: var(--muted);
  line-height: 1.55;
}

.detail-error-actions {
  margin-top: .5rem;
}

.detail-error-btn {
  border-radius: var(--radius-pill, 999px);
}

/* ── Elevated Compact Resume Prompt ───────────────────────────────── */
.resume-banner {
  display: flex;
  flex-wrap: nowrap;
  align-items: center;
  justify-content: space-between;
  gap: .5rem;
  min-width: 0;
  max-width: 100%;
  margin-top: .75rem;
  padding: .45rem .5rem .45rem .85rem;
  border: 1px solid var(--border-subtle);
  border-radius: var(--radius-md, 12px);
  background: var(--surface-1);
  box-shadow: var(--shadow-sm);
  font-size: var(--text-meta, .8125rem);
}

.resume-info {
  display: inline-flex;
  align-items: center;
  gap: .4rem;
  min-width: 0;
  flex: 1 1 auto;
  color: var(--ink-secondary);
  font-variant-numeric: tabular-nums;
}

.resume-info svg {
  width: .9rem;
  height: .9rem;
  color: var(--muted);
  flex-shrink: 0;
}

.resume-info > span {
  min-width: 0;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.resume-actions {
  display: inline-flex;
  align-items: center;
  gap: .25rem;
  flex-shrink: 0;
}

.resume-btn {
  min-height: 2rem;
  padding: .25rem .75rem;
  border-radius: var(--radius-pill, 999px);
  background: var(--surface-2);
  color: var(--ink);
  font-weight: 550;
  font-size: var(--text-meta, .8125rem);
}

.resume-btn:hover:not(:disabled) {
  background: var(--surface-hover);
}

.resume-dismiss {
  width: 2rem;
  min-width: 2rem;
  min-height: 2rem;
  padding: .35rem;
  color: var(--muted);
}

.retry-play-btn {
  margin-top: .5rem;
}

/* ── Elevated Surface-1 Description Card ──────────────────────────── */
.description {
  display: block;
  margin: .875rem 0 0;
  padding: .2rem 1rem;
  border: 1px solid var(--border-subtle);
  border-radius: var(--radius-md, 12px);
  background: var(--surface-1);
  box-shadow: var(--shadow-sm);
  font-size: var(--text-body, .875rem);
  transition: border-color var(--motion-duration) var(--motion-easing);
}

.description:hover {
  border-color: var(--border-strong);
}

.description :deep(.ui-accordion-trigger) {
  align-items: center;
  min-height: 2.75rem;
  padding: .55rem 0;
  gap: .85rem;
  color: var(--ink-secondary);
  font-size: .84rem;
  font-weight: 450;
  line-height: 1.5;
  white-space: normal;
  overflow-wrap: anywhere;
}

.description :deep(.ui-accordion-trigger:hover) {
  background: transparent;
  color: var(--ink);
}

.description :deep(.ui-accordion-trigger::after) {
  content: '展开';
  font-size: var(--text-meta, .8125rem);
  font-weight: 500;
  color: var(--muted);
  flex-shrink: 0;
}

.description :deep(.ui-accordion-trigger[aria-expanded="true"]::after) {
  content: '收起';
}

.description-panel {
  padding-bottom: .75rem;
}

.description p,
.description-body {
  margin: .2rem 0 0;
  color: var(--ink-secondary);
  font-size: .84375rem;
  white-space: pre-wrap;
  overflow-wrap: anywhere;
  line-height: 1.65;
}

.rich-inline-btn {
  display: inline-flex;
  align-items: center;
  padding: .05rem .38rem;
  margin: 0 .1rem;
  border: 0;
  border-radius: var(--radius-xs, 6px);
  background: var(--surface-2);
  color: var(--ink);
  font: inherit;
  line-height: 1.45;
  cursor: pointer;
  transition:
    background var(--motion-duration) var(--motion-easing),
    opacity var(--motion-duration) var(--motion-easing);
}

.rich-inline-btn.is-timestamp {
  font-size: .88em;
  font-weight: 500;
  font-variant-numeric: tabular-nums;
}

.rich-inline-btn.is-video-ref {
  font-family: var(--font-mono);
  font-size: .86em;
  font-variant-numeric: tabular-nums;
}

.rich-inline-link {
  display: inline;
  color: var(--ink);
  text-decoration: underline;
  text-decoration-thickness: 1px;
  text-decoration-color: var(--border-strong);
  text-underline-offset: .22em;
  overflow-wrap: anywhere;
  border-radius: 4px;
  transition:
    background var(--motion-duration) var(--motion-easing),
    text-decoration-color var(--motion-duration) var(--motion-easing);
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
  background: var(--surface-hover);
  text-decoration-color: var(--ink);
}

.rich-inline-btn:active,
.rich-inline-link:active {
  opacity: .74;
}

.rich-inline-btn:focus-visible,
.rich-inline-link:focus-visible {
  outline: 2px solid var(--focus);
  outline-offset: 2px;
}

/* ── Rounded Surface-2 #Tag Pill Chips ────────────────────────────── */
.video-tags {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: .45rem;
  margin-top: .75rem;
  padding-top: .75rem;
  border-top: 1px solid var(--border-subtle);
}

.video-tags.is-solo {
  margin-top: .25rem;
  padding-top: 0;
  border-top: 0;
}

.video-tag-link {
  display: inline-flex;
  align-items: center;
  gap: .15rem;
  max-width: 100%;
  min-height: 1.875rem;
  padding: .22rem .72rem;
  border: 1px solid var(--border-subtle);
  border-radius: var(--radius-pill, 999px);
  background: var(--surface-2);
  color: var(--ink-secondary);
  font: inherit;
  font-size: var(--text-micro, .75rem);
  font-weight: 450;
  line-height: 1.35;
  text-align: left;
  cursor: pointer;
  transition:
    color var(--motion-duration) var(--motion-easing),
    background var(--motion-duration) var(--motion-easing),
    border-color var(--motion-duration) var(--motion-easing),
    opacity var(--motion-duration) var(--motion-easing);
}

.video-tag-hash {
  color: var(--muted);
  flex-shrink: 0;
}

.video-tag-text {
  min-width: 0;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.video-tag-link:hover {
  background: var(--surface-hover);
  border-color: var(--border-strong);
  color: var(--ink);
}

.video-tag-link:active {
  opacity: .76;
}

.video-tag-link:focus-visible {
  outline: 2px solid var(--focus);
  outline-offset: 2px;
}

/* ── Mobile & Portrait Watch Layout (<= 999px) ────────────────────── */
@media (max-width: 999px) {
  .detail-topbar {
    min-height: 2.25rem;
    padding-top: .1rem;
    margin-bottom: .35rem;
  }

  .back {
    margin: 0 0 0 -.35rem;
  }

  .media-entry {
    max-height: 40svh;
  }
}

@media (max-width: 750px) {
  .detail-page,
  .watch-grid:not(.is-desktop):not(.is-zen),
  .watch-main {
    overflow-x: visible;
    overflow-y: clip;
  }

  .media-sticky-shell {
    width: calc(100% + 2.5rem);
    margin-inline: -1.25rem;
  }

  .media-entry {
    border-radius: 0;
    box-shadow: none;
    border-bottom: 1px solid var(--border-subtle);
  }

  .cover {
    border-radius: 0;
  }
}

@media (max-width: 480px) {
  .media-sticky-shell {
    width: calc(100% + 1.75rem);
    margin-inline: -0.875rem;
  }
}

@media (max-width: 600px), (pointer: coarse) {
  .detail-topbar .back {
    min-height: 2.75rem;
  }

  .description .description-body {
    line-height: 1.95;
  }

  .rich-inline-btn {
    padding: .18rem .42rem;
    margin: 0 .08rem;
  }

  .video-tag-link {
    min-height: 2.25rem;
    padding: .3rem .8rem;
  }

  .resume-btn,
  .resume-dismiss {
    min-height: 2.5rem;
  }

  .resume-dismiss {
    width: 2.5rem;
    min-width: 2.5rem;
  }
}

@media (max-width: 360px) {
  .resume-banner {
    padding: .4rem .4rem .4rem .55rem;
    gap: .35rem;
  }
  .resume-info {
    gap: .3rem;
  }
  .resume-btn {
    padding: 0 .6rem;
    font-size: .78rem;
  }
  .resume-dismiss {
    width: 2.25rem;
    min-width: 2.25rem;
  }
}

.mobile-tabs {
  flex: 1;
  min-height: 0;
  display: flex;
  flex-direction: column;
  overflow: clip;
  gap: 0;
  margin-top: .5rem;
}

.mobile-tab-bar {
  flex-shrink: 0;
  display: flex;
  align-items: center;
  flex-wrap: nowrap;
  gap: .25rem;
  width: 100%;
  min-width: 0;
  margin-bottom: .5rem;
  padding: .25rem;
  border: 1px solid var(--border-subtle);
  border-radius: var(--radius-md, 12px);
  background: var(--surface-1);
}

.mobile-tab {
  position: relative;
  flex: 1 1 auto;
  display: inline-flex;
  align-items: center;
  justify-content: center;
  gap: .22rem;
  min-width: 0;
  min-height: 2.5rem;
  padding: .4rem .3rem;
  border: 0;
  border-radius: 9px;
  background: transparent;
  color: var(--muted);
  font-size: var(--text-meta, .8125rem);
  font-weight: 500;
  white-space: nowrap;
  cursor: pointer;
  transition:
    color var(--motion-duration) var(--motion-easing),
    background var(--motion-duration) var(--motion-easing);
}

.mobile-tab:hover {
  color: var(--ink);
}

.mobile-tab:active:not(:disabled) {
  opacity: .78;
}

.mobile-tab.is-active {
  background: var(--surface-2);
  color: var(--ink);
  font-weight: 600;
}

.tab-count {
  font-size: .72rem;
  color: var(--muted);
  font-variant-numeric: tabular-nums;
}

.tab-dot {
  width: 5px;
  height: 5px;
  border-radius: 50%;
  background: var(--accent);
  flex-shrink: 0;
}

.mobile-tab-panel {
  flex: 1;
  min-height: 0;
  min-width: 0;
  overflow-y: auto;
  overflow-x: clip;
  overscroll-behavior: contain;
  padding: 0.25rem 0 1.5rem;
}

.detail-topbar:not(.is-desktop):not(.is-zen) {
  max-width: 48rem;
  margin: 0 auto .35rem;
}

@media (max-height: 760px) and (min-width: 751px) {
  .detail-topbar {
    margin-bottom: .35rem;
  }
}

@media (max-width: 600px) {
  .video-title {
    font-size: 1.0625rem;
  }

  .mobile-tab {
    min-height: 2.75rem;
  }
}
</style>
