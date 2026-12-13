<script setup lang="ts">
import { computed, nextTick, onBeforeUnmount, ref, watch } from 'vue'
import { ArrowDown, ArrowUp, GripVertical, ListOrdered, ListPlus, Radio, Repeat, Repeat1, Search, Shuffle, X } from '@lucide/vue'
import { UiButton, UiEmptyState, UiIconButton, UiSelect, type UiOption } from '@/components/ui'
import { useServices } from '@/services/context'
import { useMediaStore } from '@/stores/media'
import { usePlayerStore } from '@/stores/player'
import { useQueueStore } from '@/stores/queue'
import { useSettingsStore } from '@/stores/settings'
import { findActiveChapterIndex, type SubtitleLoopRange } from '@/stores/subtitles'
import type { VideoSeasonEpisodeModel, VideoSeasonModel } from '@/types/app'
import type { PlayMode, QueueItem } from '@/types/queue'
import type { VideoChapter } from '@/types/subtitles'

export interface WatchPartItem {
  partId: string
  label: string
  durationLabel: string
}

type PanelTab = 'chapters' | 'season' | 'parts' | 'queue'

const props = withDefaults(
  defineProps<{
    videoId: string
    parts: WatchPartItem[]
    season?: VideoSeasonModel | null
    chapters?: VideoChapter[]
    showVideoChapters?: boolean
    positionMs?: number
    activeLoop?: SubtitleLoopRange | null
    authorName?: string
    videoTitle?: string
    coverUrl?: string
    durationMs?: number
    activePartId?: string
    playPending?: string
    alwaysShow?: boolean
  }>(),
  {
    season: null,
    chapters: () => [],
    showVideoChapters: false,
    positionMs: 0,
    activeLoop: null,
    authorName: '',
    videoTitle: '',
    coverUrl: '',
    durationMs: 0,
    activePartId: '',
    playPending: '',
    alwaysShow: false,
  },
)

const emit = defineEmits<{
  playPart: [partId: string]
  openQueueItem: [item: QueueItem, index: number]
  selectSeasonEpisode: [episode: VideoSeasonEpisodeModel]
  seek: [ms: number]
  toggleChapterLoop: [chapter: VideoChapter]
}>()

const services = useServices()
const mediaStore = useMediaStore()
const playerStore = usePlayerStore()
const queueStore = useQueueStore()
const radioPending = ref(false)
const settingsStore = useSettingsStore()

const seasonListRef = ref<HTMLElement | null>(null)
const selectedSectionId = ref<number>(0)
const seasonQueueFeedback = ref('')
let seasonFeedbackTimer: ReturnType<typeof setTimeout> | null = null

const seasonSections = computed(() => props.season?.sections ?? [])
const flattenedEpisodes = computed<VideoSeasonEpisodeModel[]>(() =>
  seasonSections.value.flatMap((section) => section.episodes),
)
const totalSeasonCount = computed(() =>
  Math.max(props.season?.epCount ?? 0, flattenedEpisodes.value.length),
)
const hasChapters = computed(() => Boolean(props.showVideoChapters && props.chapters.length > 0))
const hasSeason = computed(() => Boolean(props.season && flattenedEpisodes.value.length > 0))
const hasMultipart = computed(() => props.parts.length > 1)
const hasQueue = computed(() => queueStore.items.length > 0)
const showPanel = computed(
  () => props.alwaysShow || hasChapters.value || hasSeason.value || hasMultipart.value || hasQueue.value,
)

const activeChapterIndex = computed(() =>
  hasChapters.value ? findActiveChapterIndex(props.chapters, props.positionMs) : -1,
)

function isChapterLooping(chapter: VideoChapter): boolean {
  const loop = props.activeLoop
  if (!loop) return false
  const startMs = Math.max(0, Math.round(chapter.fromMs))
  const rawEnd = Math.max(Math.round(chapter.toMs), startMs + 600)
  const endMs = props.durationMs > 0 ? Math.min(props.durationMs, rawEnd) : rawEnd
  return Math.abs(loop.startMs - startMs) <= 250 && Math.abs(loop.endMs - endMs) <= 250
}

const availableTabs = computed<PanelTab[]>(() => {
  const tabs: PanelTab[] = []
  if (hasChapters.value) tabs.push('chapters')
  if (hasSeason.value) tabs.push('season')
  if (hasMultipart.value) tabs.push('parts')
  if (hasQueue.value) tabs.push('queue')
  return tabs
})
const showToggle = computed(() => availableTabs.value.length > 1)

const activeTab = ref<PanelTab>(availableTabs.value[0] ?? 'parts')
const modePending = ref(false)
const modeError = ref('')

watch(
  availableTabs,
  (tabs) => {
    if (!tabs.length) return
    if (!tabs.includes(activeTab.value)) {
      activeTab.value = tabs[0]!
    }
  },
  { immediate: true },
)

const effectiveTab = computed<PanelTab>(() => {
  if (showToggle.value && availableTabs.value.includes(activeTab.value)) {
    return activeTab.value
  }
  if (hasChapters.value) return 'chapters'
  if (hasSeason.value) return 'season'
  if (hasMultipart.value) return 'parts'
  if (hasQueue.value) return 'queue'
  return props.parts.length > 0 ? 'parts' : 'queue'
})

watch(
  [() => props.season, () => props.videoId] as const,
  ([season, id]) => {
    if (!season || !season.sections.length) {
      selectedSectionId.value = 0
      return
    }
    const matchingSection = season.sections.find((section) =>
      section.episodes.some((ep) => ep.videoId === id),
    )
    selectedSectionId.value = (matchingSection ?? season.sections[0]!).sectionId
  },
  { immediate: true },
)

const sectionOptions = computed<UiOption[]>(() =>
  seasonSections.value.map((section) => ({
    value: section.sectionId,
    label: `${section.title}（${section.episodes.length}）`,
  })),
)

const activeSection = computed(
  () =>
    seasonSections.value.find((section) => section.sectionId === selectedSectionId.value) ??
    seasonSections.value[0] ??
    null,
)

const visibleEpisodes = computed<VideoSeasonEpisodeModel[]>(
  () => activeSection.value?.episodes ?? [],
)

const activeSeasonGlobalIndex = computed(() =>
  flattenedEpisodes.value.findIndex((ep) => ep.videoId === props.videoId),
)

const seasonPositionLabel = computed(() => {
  const total = totalSeasonCount.value
  if (activeSeasonGlobalIndex.value >= 0) {
    return `${activeSeasonGlobalIndex.value + 1} / ${total}`
  }
  return `共 ${total} 集`
})

const displayQueuePosition = computed(() => {
  if (!queueStore.items.length) return '0/0'
  const index = queueStore.currentIndex >= 0 ? queueStore.currentIndex + 1 : 0
  return `${index}/${queueStore.items.length}`
})

const playModeLabel = computed(() => {
  switch (queueStore.playMode) {
    case 'loop':
      return '列表循环'
    case 'single':
      return '单曲循环'
    case 'shuffle':
      return '随机'
    default:
      return '顺序'
  }
})

watch(
  [effectiveTab, selectedSectionId, () => props.videoId] as const,
  ([tab]) => {
    if (tab !== 'season') return
    void nextTick(() => {
      const container = seasonListRef.value
      if (!container) return
      const activeRow = container.querySelector<HTMLElement>('.season-row.active')
      if (!activeRow || typeof activeRow.scrollIntoView !== 'function') return
      const reducedMotion =
        typeof window !== 'undefined' &&
        typeof window.matchMedia === 'function' &&
        window.matchMedia('(prefers-reduced-motion: reduce)').matches
      activeRow.scrollIntoView({
        block: 'nearest',
        behavior: reducedMotion ? 'auto' : 'smooth',
      })
    })
  },
  { immediate: true },
)

onBeforeUnmount(() => {
  if (seasonFeedbackTimer) {
    clearTimeout(seasonFeedbackTimer)
    seasonFeedbackTimer = null
  }
})

function handleSelectSection(value: string | number) {
  const numeric = typeof value === 'number' ? value : Number.parseInt(value, 10)
  if (Number.isFinite(numeric)) {
    selectedSectionId.value = numeric
  }
}

function handleSelectEpisode(episode: VideoSeasonEpisodeModel) {
  if (episode.coverId) {
    mediaStore.remember({
      mediaKey: episode.videoId,
      title: episode.title,
      authorName: props.authorName,
      coverUrl: episode.coverId,
    })
  }
  emit('selectSeasonEpisode', episode)
}

function handleEnqueueSeason() {
  const episodes = flattenedEpisodes.value
  if (!episodes.length) return
  const items: QueueItem[] = episodes.map((ep) => ({
    videoId: ep.videoId,
    partId: ep.partId,
    title: ep.title,
    authorName: props.authorName,
    coverId: ep.coverId,
    durationMs: ep.durationMs,
  }))
  queueStore.enqueueAll(items)
  seasonQueueFeedback.value = `已将合集 ${episodes.length} 集加入队列`
  if (seasonFeedbackTimer) clearTimeout(seasonFeedbackTimer)
  seasonFeedbackTimer = setTimeout(() => {
    seasonQueueFeedback.value = ''
    seasonFeedbackTimer = null
  }, 2200)
}

async function handleStartRadio() {
  if (radioPending.value || !props.videoId) return
  radioPending.value = true
  modeError.value = ''
  try {
    const related =
      typeof services.catalog?.related === 'function'
        ? await services.catalog.related(props.videoId)
        : []
    const session = playerStore.session
    const seedPartId =
      props.activePartId || (session?.videoId === props.videoId ? session.partId : '') || props.parts[0]?.partId || ''
    queueStore.startRadio(
      {
        videoId: props.videoId,
        partId: seedPartId,
        title: props.videoTitle || session?.title || props.videoId,
        authorName: props.authorName || session?.authorName || '',
        coverId: props.coverUrl || undefined,
        durationMs: props.durationMs || (session?.videoId === props.videoId ? session.durationMs : 0),
      },
      related.map((card) => ({
        videoId: card.videoId,
        partId: '',
        title: card.title,
        authorName: card.authorName,
        authorId: card.authorId ?? null,
        coverId: card.coverId,
        durationMs: card.durationMs,
      })),
    )
    activeTab.value = 'queue'
  } catch {
    modeError.value = '开启相似电台失败，请重试'
  } finally {
    radioPending.value = false
  }
}

function handleStopRadio() {
  queueStore.stopRadio()
}

async function handleCyclePlayMode() {
  if (modePending.value) return
  const previous: PlayMode = queueStore.playMode
  modeError.value = ''
  const next = queueStore.cyclePlayMode()
  settingsStore.patch({ playMode: next })
  modePending.value = true
  try {
    await services.settings.update({ playMode: next })
  } catch {
    queueStore.setPlayMode(previous)
    settingsStore.patch({ playMode: previous })
    modeError.value = '播放模式保存失败'
  } finally {
    modePending.value = false
  }
}

function isQueueItemActive(item: QueueItem, index: number): boolean {
  if (queueStore.currentIndex === index) return true
  if (item.videoId !== props.videoId) return false
  return !item.partId || !props.activePartId || item.partId === props.activePartId
}

function formatEpisodeIndex(index: number): string {
  return String(index + 1).padStart(2, '0')
}

function formatDuration(ms: number): string {
  const totalSec = Math.max(0, Math.floor(ms / 1000))
  const hours = Math.floor(totalSec / 3600)
  const mins = Math.floor((totalSec % 3600) / 60)
  const secs = totalSec % 60
  if (hours > 0) {
    return `${hours}:${String(mins).padStart(2, '0')}:${String(secs).padStart(2, '0')}`
  }
  return `${String(mins).padStart(2, '0')}:${String(secs).padStart(2, '0')}`
}

const LIST_FILTER_THRESHOLD = 15
const chaptersFilter = ref('')
const seasonFilter = ref('')
const partsFilter = ref('')

const showChaptersFilter = computed(() => props.chapters.length >= LIST_FILTER_THRESHOLD)
const filteredChapters = computed<Array<{ chapter: VideoChapter; originalIndex: number }>>(() => {
  const list = props.chapters
  const q = showChaptersFilter.value ? chaptersFilter.value.trim().toLowerCase() : ''
  if (!q) return list.map((chapter, originalIndex) => ({ chapter, originalIndex }))
  const matched: Array<{ chapter: VideoChapter; originalIndex: number }> = []
  for (let originalIndex = 0; originalIndex < list.length; originalIndex++) {
    const chapter = list[originalIndex]!
    const num = String(originalIndex + 1)
    if (
      chapter.title.toLowerCase().includes(q) ||
      num.includes(q) ||
      formatDuration(chapter.fromMs).includes(q)
    ) {
      matched.push({ chapter, originalIndex })
    }
  }
  return matched
})

const showSeasonFilter = computed(() => visibleEpisodes.value.length >= LIST_FILTER_THRESHOLD)
const showPartsFilter = computed(() => props.parts.length >= LIST_FILTER_THRESHOLD)

const filteredSeasonEpisodes = computed<Array<{ episode: VideoSeasonEpisodeModel; originalIndex: number }>>(() => {
  const list = visibleEpisodes.value
  const q = showSeasonFilter.value ? seasonFilter.value.trim().toLowerCase() : ''
  if (!q) return list.map((episode, originalIndex) => ({ episode, originalIndex }))
  const matched: Array<{ episode: VideoSeasonEpisodeModel; originalIndex: number }> = []
  for (let originalIndex = 0; originalIndex < list.length; originalIndex++) {
    const episode = list[originalIndex]!
    const num = String(originalIndex + 1)
    const padded = formatEpisodeIndex(originalIndex)
    if (
      episode.title.toLowerCase().includes(q) ||
      num.includes(q) ||
      padded.includes(q) ||
      `p${num}`.includes(q)
    ) {
      matched.push({ episode, originalIndex })
    }
  }
  return matched
})

const filteredParts = computed<Array<{ part: WatchPartItem; originalIndex: number }>>(() => {
  const list = props.parts
  const q = showPartsFilter.value ? partsFilter.value.trim().toLowerCase() : ''
  if (!q) return list.map((part, originalIndex) => ({ part, originalIndex }))
  const matched: Array<{ part: WatchPartItem; originalIndex: number }> = []
  for (let originalIndex = 0; originalIndex < list.length; originalIndex++) {
    const part = list[originalIndex]!
    const num = String(originalIndex + 1)
    if (
      part.label.toLowerCase().includes(q) ||
      num.includes(q) ||
      `p${num}`.includes(q)
    ) {
      matched.push({ part, originalIndex })
    }
  }
  return matched
})

function onFilterKeydown(kind: 'chapters' | 'season' | 'parts', event: KeyboardEvent) {
  const targetRef = kind === 'chapters' ? chaptersFilter : kind === 'season' ? seasonFilter : partsFilter
  if (event.key === 'Escape') {
    if (targetRef.value.length > 0) {
      event.preventDefault()
      event.stopPropagation()
      targetRef.value = ''
    }
    return
  }
  event.stopPropagation()
}

watch(
  () => [props.season?.seasonId, selectedSectionId.value] as const,
  () => {
    seasonFilter.value = ''
  },
)

watch(
  () => [props.videoId, props.activePartId] as const,
  () => {
    partsFilter.value = ''
    chaptersFilter.value = ''
  },
)

const FINE_POINTER_QUERY = '(hover: hover) and (pointer: fine)'
const queueListRef = ref<HTMLElement | null>(null)
const canPointerDrag = ref(false)
const reordering = ref(false)
const draggingIndex = ref<number | null>(null)
const dropTarget = ref<{ index: number; position: 'before' | 'after' } | null>(null)
const liveAnnouncement = ref('')
let finePointerMedia: MediaQueryList | null = null
let announcementTimer: ReturnType<typeof setTimeout> | null = null

function updatePointerDragCapability() {
  canPointerDrag.value = Boolean(finePointerMedia?.matches)
}

if (typeof window !== 'undefined' && typeof window.matchMedia === 'function') {
  finePointerMedia = window.matchMedia(FINE_POINTER_QUERY)
  updatePointerDragCapability()
  if (typeof finePointerMedia.addEventListener === 'function') {
    finePointerMedia.addEventListener('change', updatePointerDragCapability)
  }
}

const canReorderQueue = computed(() => queueStore.items.length > 1)
const rowDraggable = computed(() => canPointerDrag.value && !reordering.value && canReorderQueue.value)

function resetDragState() {
  draggingIndex.value = null
  dropTarget.value = null
}

function announceMove(toIndex: number) {
  if (announcementTimer) {
    clearTimeout(announcementTimer)
    announcementTimer = null
  }
  liveAnnouncement.value = ''
  void nextTick(() => {
    liveAnnouncement.value = `已移至第 ${toIndex + 1} 位`
    announcementTimer = setTimeout(() => {
      liveAnnouncement.value = ''
      announcementTimer = null
    }, 1500)
  })
}

function focusQueueRow(index: number) {
  void nextTick(() => {
    const buttons = queueListRef.value?.querySelectorAll<HTMLButtonElement>('.queue-select')
    buttons?.[index]?.focus()
  })
}

function moveQueueItem(fromIndex: number, toIndex: number, keepRowFocus = false) {
  if (!queueStore.moveItem(fromIndex, toIndex)) return
  announceMove(toIndex)
  if (keepRowFocus) {
    focusQueueRow(toIndex)
  }
}

function toggleReorderMode() {
  if (!canReorderQueue.value) {
    reordering.value = false
    return
  }
  reordering.value = !reordering.value
  resetDragState()
}

function onQueueDragStart(index: number, event: DragEvent) {
  if (!rowDraggable.value) {
    event.preventDefault()
    return
  }
  const target = event.target as HTMLElement | null
  if (target?.closest('button.remove-btn, button.reorder-step-btn')) {
    event.preventDefault()
    return
  }
  draggingIndex.value = index
  if (event.dataTransfer) {
    event.dataTransfer.effectAllowed = 'move'
    event.dataTransfer.setData('text/plain', String(index))
  }
}

function onQueueDragOver(index: number, event: DragEvent) {
  if (!rowDraggable.value || draggingIndex.value === null) return
  event.preventDefault()
  if (event.dataTransfer) {
    event.dataTransfer.dropEffect = 'move'
  }
  const rowEl = event.currentTarget as HTMLElement | null
  if (!rowEl) return
  const rect = rowEl.getBoundingClientRect()
  const position = event.clientY < rect.top + rect.height / 2 ? 'before' : 'after'
  dropTarget.value = { index, position }
}

function onQueueDrop(event: DragEvent) {
  if (!rowDraggable.value || draggingIndex.value === null) return
  event.preventDefault()
  const from = draggingIndex.value
  const target = dropTarget.value
  resetDragState()
  if (!target) return
  let to = target.position === 'before' ? target.index : target.index + 1
  if (from < to) to -= 1
  to = Math.max(0, Math.min(to, queueStore.items.length - 1))
  if (from !== to) {
    moveQueueItem(from, to)
  }
}

function onQueueDragEnd() {
  resetDragState()
}

function onQueueRowKeydown(index: number, event: KeyboardEvent) {
  if (!event.altKey || !canReorderQueue.value) return
  if (event.key === 'ArrowUp') {
    event.preventDefault()
    event.stopPropagation()
    if (index > 0) moveQueueItem(index, index - 1, true)
  } else if (event.key === 'ArrowDown') {
    event.preventDefault()
    event.stopPropagation()
    if (index < queueStore.items.length - 1) moveQueueItem(index, index + 1, true)
  }
}

watch(
  () => queueStore.items.length,
  (len) => {
    if (len <= 1) {
      reordering.value = false
      resetDragState()
    }
  },
)

watch(
  effectiveTab,
  (tab) => {
    if (tab !== 'queue') {
      reordering.value = false
      resetDragState()
    }
  },
)

onBeforeUnmount(() => {
  if (finePointerMedia && typeof finePointerMedia.removeEventListener === 'function') {
    finePointerMedia.removeEventListener('change', updatePointerDragCapability)
  }
  if (announcementTimer) {
    clearTimeout(announcementTimer)
    announcementTimer = null
  }
})
</script>

<template>
  <section v-if="showPanel" class="queue-panel" aria-label="合集、分P与播放队列">
    <header v-if="showToggle || effectiveTab !== 'season'" class="panel-header">
      <div v-if="showToggle" class="editorial-tabs" role="tablist" aria-label="切换章节、合集、分P与播放队列">
        <button
          v-if="hasChapters"
          type="button"
          role="tab"
          class="editorial-tab"
          :class="{ 'is-active': activeTab === 'chapters' }"
          :aria-selected="activeTab === 'chapters'"
          @click="activeTab = 'chapters'"
        >
          章节 <span class="tab-count">{{ chapters.length }}</span>
        </button>
        <button
          v-if="hasSeason"
          type="button"
          role="tab"
          class="editorial-tab"
          :class="{ 'is-active': activeTab === 'season' }"
          :aria-selected="activeTab === 'season'"
          @click="activeTab = 'season'"
        >
          合集 <span class="tab-count">{{ totalSeasonCount }}</span>
        </button>
        <button
          v-if="hasMultipart"
          type="button"
          role="tab"
          class="editorial-tab"
          :class="{ 'is-active': activeTab === 'parts' }"
          :aria-selected="activeTab === 'parts'"
          @click="activeTab = 'parts'"
        >
          分 P <span class="tab-count">{{ parts.length }}</span>
        </button>
        <button
          v-if="hasQueue"
          type="button"
          role="tab"
          class="editorial-tab"
          :class="{ 'is-active': activeTab === 'queue' }"
          :aria-selected="activeTab === 'queue'"
          @click="activeTab = 'queue'"
        >
          {{ availableTabs.length >= 4 ? '队列' : '播放队列' }} <span class="tab-count">{{ queueStore.items.length }}</span>
        </button>
      </div>
      <template v-else-if="effectiveTab === 'chapters'">
        <h2>视频章节</h2>
        <span class="panel-count">共 {{ chapters.length }} 章</span>
      </template>
      <template v-else-if="effectiveTab === 'parts'">
        <h2>分 P 列表</h2>
        <span class="panel-count">共 {{ parts.length }} P</span>
      </template>
      <template v-else>
        <h2>播放队列</h2>
        <span class="panel-count">{{ displayQueuePosition }}</span>
      </template>
    </header>

    <div v-if="queueStore.radioActive" class="radio-banner" data-testid="watch-radio-banner">
      <span class="radio-banner-copy">
        <Radio class="radio-icon is-active" aria-hidden="true" />
        <span>相似电台 · 自动续播相关推荐</span>
      </span>
      <button
        type="button"
        class="radio-stop-btn"
        aria-label="退出电台"
        @click="handleStopRadio"
      >
        退出电台
      </button>
    </div>

    <div v-if="effectiveTab === 'chapters' && hasChapters" class="chapters-content" data-testid="watch-chapters-section">
      <div v-if="showChaptersFilter" class="list-filter-row" data-testid="chapters-filter-row">
        <Search class="list-filter-icon" aria-hidden="true" />
        <input
          v-model="chaptersFilter"
          type="text"
          class="list-filter-input"
          placeholder="筛章节…"
          aria-label="筛选章节"
          data-testid="chapters-filter-input"
          @keydown="onFilterKeydown('chapters', $event)"
        />
        <button
          v-if="chaptersFilter.length > 0"
          type="button"
          class="list-filter-clear"
          aria-label="清空章节筛选"
          data-testid="chapters-filter-clear"
          @click="chaptersFilter = ''"
        >
          <X />
        </button>
      </div>

      <p
        v-if="showChaptersFilter && filteredChapters.length === 0"
        class="filter-empty"
        data-testid="chapters-filter-empty"
      >
        未找到匹配的章节
      </p>
      <div v-else class="chapters-list" role="list" aria-label="视频章节列表">
        <div
          v-for="{ chapter, originalIndex } in filteredChapters"
          :key="`${chapter.fromMs}-${originalIndex}`"
          class="chapter-row"
          :class="{ active: originalIndex === activeChapterIndex, 'is-looping': isChapterLooping(chapter) }"
          role="listitem"
          data-testid="chapter-row"
        >
          <button
            type="button"
            class="chapter-select"
            data-testid="chapter-seek-btn"
            :aria-current="originalIndex === activeChapterIndex ? 'true' : undefined"
            @click="emit('seek', chapter.fromMs)"
          >
            <span class="row-time">{{ formatDuration(chapter.fromMs) }}</span>
            <span class="row-title" :title="chapter.title">{{ chapter.title }}</span>
          </button>
          <button
            type="button"
            class="chapter-loop-btn"
            :class="{ 'is-looping': isChapterLooping(chapter) }"
            :aria-label="isChapterLooping(chapter) ? '取消循环此章节' : '循环此章节'"
            :aria-pressed="isChapterLooping(chapter)"
            data-testid="chapter-loop-btn"
            @click.stop="emit('toggleChapterLoop', chapter)"
          >
            <Repeat aria-hidden="true" />
          </button>
        </div>
      </div>
    </div>

    <div v-else-if="effectiveTab === 'season' && season" class="season-content" aria-label="视频合集">
      <div class="season-header">
        <div class="season-title-row">
          <h2 class="season-title" :title="season.title">{{ season.title }}</h2>
          <span class="season-pos">{{ seasonPositionLabel }}</span>
        </div>
        <div class="season-toolbar">
          <UiSelect
            v-if="seasonSections.length > 1"
            class="season-section-select"
            :model-value="selectedSectionId"
            :items="sectionOptions"
            aria-label="选择合集分节"
            @update:model-value="handleSelectSection"
          />
          <span v-else class="season-section-spacer" aria-hidden="true" />
          <UiButton
            class="text-button season-enqueue-btn"
            aria-label="将合集全部加入播放队列"
            @click="handleEnqueueSeason"
          >
            <ListPlus />
            <span>加入队列</span>
          </UiButton>
        </div>
        <p v-if="seasonQueueFeedback" class="season-feedback" role="status">{{ seasonQueueFeedback }}</p>
      </div>

      <div v-if="showSeasonFilter" class="list-filter-row" data-testid="season-filter-row">
        <Search class="list-filter-icon" aria-hidden="true" />
        <input
          v-model="seasonFilter"
          type="text"
          class="list-filter-input"
          placeholder="筛合集…"
          aria-label="筛选合集"
          data-testid="season-filter-input"
          @keydown="onFilterKeydown('season', $event)"
        />
        <button
          v-if="seasonFilter.length > 0"
          type="button"
          class="list-filter-clear"
          aria-label="清空合集筛选"
          data-testid="season-filter-clear"
          @click="seasonFilter = ''"
        >
          <X />
        </button>
      </div>

      <p
        v-if="showSeasonFilter && filteredSeasonEpisodes.length === 0"
        class="filter-empty"
        data-testid="season-filter-empty"
      >
        未找到匹配的分集
      </p>
      <div v-else ref="seasonListRef" class="season-list" aria-label="合集剧集列表">
        <button
          v-for="{ episode, originalIndex } in filteredSeasonEpisodes"
          :key="`${episode.epId}-${episode.videoId}`"
          type="button"
          class="season-row"
          :class="{ active: episode.videoId === videoId }"
          :aria-label="`播放合集 ${episode.title}`"
          :aria-current="episode.videoId === videoId ? 'true' : undefined"
          @click="handleSelectEpisode(episode)"
        >
          <span class="row-index">{{ formatEpisodeIndex(originalIndex) }}</span>
          <span class="row-title" :title="episode.title">{{ episode.title }}</span>
          <span v-if="episode.durationMs > 0" class="row-time">{{ formatDuration(episode.durationMs) }}</span>
        </button>
      </div>
    </div>

    <div v-else-if="effectiveTab === 'parts'" class="parts-content">
      <div v-if="showPartsFilter" class="list-filter-row" data-testid="parts-filter-row">
        <Search class="list-filter-icon" aria-hidden="true" />
        <input
          v-model="partsFilter"
          type="text"
          class="list-filter-input"
          placeholder="筛分 P…"
          aria-label="筛选分 P"
          data-testid="parts-filter-input"
          @keydown="onFilterKeydown('parts', $event)"
        />
        <button
          v-if="partsFilter.length > 0"
          type="button"
          class="list-filter-clear"
          aria-label="清空分 P 筛选"
          data-testid="parts-filter-clear"
          @click="partsFilter = ''"
        >
          <X />
        </button>
      </div>

      <p
        v-if="showPartsFilter && filteredParts.length === 0"
        class="filter-empty"
        data-testid="parts-filter-empty"
      >
        未找到匹配的分集
      </p>
      <div v-else class="parts-list" aria-label="分 P 列表">
        <UiButton
          v-for="{ part, originalIndex } in filteredParts"
          :key="part.partId"
          class="part-row"
          :class="{ active: part.partId === activePartId }"
          :aria-label="`播放分P ${part.label}`"
          :aria-current="part.partId === activePartId ? 'true' : undefined"
          :loading="playPending === part.partId"
          @click="emit('playPart', part.partId)"
        >
          <span class="row-index">{{ originalIndex + 1 }}</span>
          <span class="row-title">{{ part.label }}</span>
          <span class="row-time">{{ part.durationLabel }}</span>
        </UiButton>
      </div>
    </div>

    <div v-else class="queue-content">
      <div v-if="hasQueue" class="queue-toolbar">
        <span v-if="showToggle" class="queue-progress">{{ displayQueuePosition }}</span>
        <div class="queue-controls">
          <UiButton
            class="text-button mode-btn"
            :disabled="modePending"
            :aria-label="`切换播放模式，当前${playModeLabel}`"
            @click="handleCyclePlayMode"
          >
            <Repeat v-if="queueStore.playMode === 'loop'" />
            <Repeat1 v-else-if="queueStore.playMode === 'single'" />
            <Shuffle v-else-if="queueStore.playMode === 'shuffle'" />
            <ListOrdered v-else />
            <span>{{ playModeLabel }}</span>
          </UiButton>
          <UiButton
            v-if="!queueStore.radioActive && !reordering"
            class="text-button radio-btn"
            :disabled="radioPending"
            aria-label="开启相似电台"
            @click="handleStartRadio"
          >
            <Radio />
            <span>电台</span>
          </UiButton>
          <button
            v-if="canReorderQueue"
            type="button"
            class="reorder-toggle-btn"
            :class="{ 'is-active': reordering }"
            :aria-pressed="reordering"
            :aria-label="reordering ? '完成队列排序' : '进入队列排序模式'"
            @click="toggleReorderMode"
          >
            {{ reordering ? '完成' : '排序' }}
          </button>
          <UiButton
            v-if="!reordering"
            class="text-button clear-btn"
            aria-label="清空播放队列"
            @click="queueStore.clear()"
          >
            清空
          </UiButton>
        </div>
      </div>

      <span class="sr-only" aria-live="polite" role="status">{{ liveAnnouncement }}</span>

      <p v-if="modeError" class="mode-error" role="alert">{{ modeError }}</p>

      <ul v-if="hasQueue" ref="queueListRef" class="queue-list">
        <li
          v-for="(item, index) in queueStore.items"
          :key="`${item.videoId}-${item.partId}-${index}`"
          class="queue-row"
          :class="{
            active: isQueueItemActive(item, index),
            'is-reordering': reordering,
            'is-dragging': draggingIndex === index,
            'is-drop-before': dropTarget?.index === index && dropTarget.position === 'before',
            'is-drop-after': dropTarget?.index === index && dropTarget.position === 'after',
          }"
          :draggable="rowDraggable"
          @dragstart="onQueueDragStart(index, $event)"
          @dragover="onQueueDragOver(index, $event)"
          @drop="onQueueDrop($event)"
          @dragend="onQueueDragEnd"
        >
          <span
            v-if="rowDraggable"
            class="drag-handle"
            aria-hidden="true"
            title="拖拽调整顺序"
          >
            <GripVertical />
          </span>
          <button
            type="button"
            class="queue-select"
            :aria-current="isQueueItemActive(item, index) ? 'true' : undefined"
            @click="emit('openQueueItem', item, index)"
            @keydown="onQueueRowKeydown(index, $event)"
          >
            <span class="row-index">{{ index + 1 }}</span>
            <span class="queue-text">
              <strong class="row-title">{{ item.title }}</strong>
              <small class="row-sub">{{ item.authorName }}</small>
            </span>
            <span v-if="item.durationMs > 0" class="row-time">{{ formatDuration(item.durationMs) }}</span>
          </button>
          <div v-if="reordering" class="reorder-controls">
            <UiIconButton
              class="reorder-step-btn"
              :aria-label="`上移 ${item.title}`"
              :disabled="index === 0"
              @click="moveQueueItem(index, index - 1)"
            >
              <ArrowUp />
            </UiIconButton>
            <UiIconButton
              class="reorder-step-btn"
              :aria-label="`下移 ${item.title}`"
              :disabled="index === queueStore.items.length - 1"
              @click="moveQueueItem(index, index + 1)"
            >
              <ArrowDown />
            </UiIconButton>
          </div>
          <UiIconButton
            v-else
            class="remove-btn"
            :aria-label="`从队列移除 ${item.title}`"
            @click="queueStore.removeAt(index)"
          >
            <X />
          </UiIconButton>
        </li>
      </ul>

      <UiEmptyState v-else>
        播放队列为空，可在收藏夹或视频更多菜单中添加
      </UiEmptyState>
    </div>
  </section>
</template>

<style scoped>
.queue-panel {
  display: grid;
  gap: .5rem;
  padding-bottom: .75rem;
  border-bottom: 1px solid var(--line);
}

.panel-header {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: .5rem;
  border-bottom: 1px solid var(--line);
  padding-bottom: .15rem;
}

.panel-header h2 {
  font-size: .88rem;
  font-weight: 550;
  color: var(--ink);
  padding: .35rem 0;
}

.panel-count {
  font-size: .75rem;
  color: var(--muted);
  font-variant-numeric: tabular-nums;
}

.editorial-tabs {
  display: flex;
  align-items: center;
  gap: 1.1rem;
  min-width: 0;
}

.editorial-tab {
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
  font-size: .82rem;
  font-weight: 450;
  white-space: nowrap;
  transition: color var(--motion-duration) var(--motion-easing);
}

.editorial-tab:hover {
  background: transparent;
  color: var(--ink);
}

.editorial-tab:active:not(:disabled) {
  background: var(--soft);
  opacity: .78;
}

.editorial-tab.is-active {
  color: var(--ink);
  font-weight: 550;
}

.editorial-tab::after {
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

.editorial-tab.is-active::after {
  transform: scaleX(1);
}

.tab-count {
  font-size: .74rem;
  color: var(--muted);
  font-variant-numeric: tabular-nums;
}

.season-content {
  display: grid;
  gap: .35rem;
}

.season-header {
  display: grid;
  gap: .25rem;
  padding-bottom: .35rem;
  border-bottom: 1px solid var(--line);
}

.season-title-row {
  display: flex;
  align-items: baseline;
  justify-content: space-between;
  gap: .75rem;
  min-width: 0;
}

.season-title {
  margin: 0;
  min-width: 0;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
  font-size: .88rem;
  font-weight: 550;
  color: var(--ink);
}

.season-pos {
  flex-shrink: 0;
  font-size: .75rem;
  color: var(--muted);
  font-variant-numeric: tabular-nums;
}

.season-toolbar {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: .5rem;
  min-width: 0;
}

.season-section-select {
  min-width: 0;
  max-width: 13rem;
  min-height: 2.5rem;
  font-size: .8rem;
  color: var(--muted);
}

.season-section-spacer {
  flex: 1 1 auto;
}

.season-enqueue-btn {
  flex-shrink: 0;
  min-height: 2.5rem;
  padding: .35rem .5rem;
  font-size: .78rem;
  color: var(--muted);
}

.season-enqueue-btn:hover:not(:disabled) {
  background: var(--soft);
  color: var(--ink);
}

.season-enqueue-btn:active:not(:disabled) {
  background: var(--soft);
  opacity: .78;
}

.season-enqueue-btn svg {
  width: .9rem;
  height: .9rem;
}

.season-feedback {
  margin: 0;
  font-size: .75rem;
  color: var(--muted);
}

.season-list {
  display: grid;
  max-height: 22rem;
  overflow-y: auto;
  overscroll-behavior: contain;
}

.season-row {
  width: 100%;
  min-height: 3rem;
  display: grid;
  grid-template-columns: 1.65rem minmax(0, 1fr) auto;
  align-items: center;
  text-align: left;
  gap: .5rem;
  padding: .45rem .5rem;
  border: 0;
  border-left: 2px solid transparent;
  border-bottom: 1px solid var(--line);
  border-radius: 0;
  background: transparent;
  color: var(--ink);
  font-size: .83rem;
  cursor: pointer;
  transition: background var(--motion-duration) var(--motion-easing), opacity var(--motion-duration) var(--motion-easing);
}

.season-row:hover:not(:disabled) {
  background: var(--soft);
}

.season-row:active:not(:disabled) {
  background: var(--soft);
  opacity: .72;
}

.season-row.active {
  border-left-color: var(--ink);
  background: var(--soft);
  font-weight: 600;
}

.parts-list {
  display: grid;
  max-height: 20rem;
  overflow-y: auto;
}

.part-row {
  width: 100%;
  min-height: 2.75rem;
  display: grid;
  grid-template-columns: 1.5rem minmax(0, 1fr) auto;
  align-items: center;
  text-align: left;
  justify-content: start;
  gap: .5rem;
  padding: .45rem .5rem;
  border: 0;
  border-left: 2px solid transparent;
  border-bottom: 1px solid var(--line);
  border-radius: 0;
  background: transparent;
  font-size: .83rem;
}

.part-row:hover:not(:disabled) {
  background: var(--soft);
}

.part-row:active:not(:disabled) {
  background: var(--soft);
  opacity: .78;
}

.part-row.active {
  border-left-color: var(--ink);
  background: var(--soft);
  font-weight: 600;
}

.row-index {
  color: var(--muted);
  font-size: .74rem;
  font-variant-numeric: tabular-nums;
}

.row-title {
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
  font-weight: inherit;
}

.row-time {
  color: var(--muted);
  font-size: .72rem;
  font-variant-numeric: tabular-nums;
}

.queue-content {
  display: grid;
  gap: .35rem;
}

.parts-content {
  display: grid;
  gap: .35rem;
}

.list-filter-row {
  display: flex;
  align-items: center;
  gap: .4rem;
  min-width: 0;
  padding: .1rem 0;
  border-bottom: 1px solid var(--line);
  transition: border-color var(--motion-duration) var(--motion-easing);
}

.list-filter-row:focus-within {
  border-bottom-color: var(--ink);
}

.list-filter-icon {
  width: .88rem;
  height: .88rem;
  color: var(--muted);
  flex-shrink: 0;
}

.list-filter-input {
  flex: 1;
  min-width: 0;
  min-height: 2.5rem;
  padding: .3rem 0;
  border: 0;
  border-radius: 0;
  background: transparent;
  color: var(--ink);
  font: inherit;
  font-size: .8rem;
}

.list-filter-input:focus {
  outline: none;
}

.list-filter-input::placeholder {
  color: var(--muted);
}

.list-filter-clear {
  display: inline-flex;
  align-items: center;
  justify-content: center;
  width: 2.5rem;
  min-width: 2.5rem;
  min-height: 2.5rem;
  padding: 0;
  border: 0;
  border-radius: var(--ui-radius, .25rem);
  background: transparent;
  color: var(--muted);
  cursor: pointer;
  flex-shrink: 0;
}

.list-filter-clear:hover {
  background: var(--soft);
  color: var(--ink);
}

.list-filter-clear:active {
  background: var(--soft);
  opacity: .72;
}

.list-filter-clear svg {
  width: .85rem;
  height: .85rem;
}

.filter-empty {
  margin: 0;
  padding: 1.25rem 0;
  color: var(--muted);
  font-size: .8rem;
  text-align: center;
}

.queue-toolbar {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: .5rem;
  padding-bottom: .25rem;
  border-bottom: 1px solid var(--line);
}

.queue-progress {
  font-size: .75rem;
  color: var(--muted);
  font-variant-numeric: tabular-nums;
}

.queue-controls {
  margin-left: auto;
  display: inline-flex;
  align-items: center;
  gap: .25rem;
}

.mode-btn,
.clear-btn {
  min-height: 2.5rem;
  padding: .35rem .5rem;
  font-size: .78rem;
  color: var(--muted);
}

.mode-btn:hover:not(:disabled),
.clear-btn:hover:not(:disabled) {
  background: var(--soft);
  color: var(--ink);
}

.mode-btn:active:not(:disabled),
.clear-btn:active:not(:disabled) {
  background: var(--soft);
  opacity: .78;
}

.mode-btn svg {
  width: .9rem;
  height: .9rem;
}

.mode-error {
  font-size: .76rem;
  color: var(--error);
}

.queue-list {
  display: grid;
  margin: 0;
  padding: 0;
  list-style: none;
  max-height: 20rem;
  overflow-y: auto;
}

.queue-row {
  display: flex;
  align-items: center;
  border-left: 2px solid transparent;
  border-bottom: 1px solid var(--line);
}

.queue-row.active {
  border-left-color: var(--ink);
  background: var(--soft);
}

.queue-row.is-dragging {
  opacity: .45;
}

.queue-row.is-drop-before {
  box-shadow: inset 0 2px 0 0 var(--ink);
}

.queue-row.is-drop-after {
  box-shadow: inset 0 -2px 0 0 var(--ink);
}

.drag-handle {
  display: none;
  align-items: center;
  justify-content: center;
  width: 1.2rem;
  flex-shrink: 0;
  color: var(--muted);
  cursor: grab;
  opacity: 0;
  transition: opacity var(--motion-duration) var(--motion-easing);
}

.drag-handle svg {
  width: .88rem;
  height: .88rem;
}

@media (hover: hover) and (pointer: fine) {
  .drag-handle {
    display: inline-flex;
  }

  .queue-row:hover .drag-handle,
  .queue-row:focus-within .drag-handle,
  .queue-row.is-dragging .drag-handle {
    opacity: .65;
  }

  .queue-row.is-dragging .drag-handle {
    cursor: grabbing;
    opacity: 1;
  }
}

.queue-select {
  flex: 1;
  min-width: 0;
  display: grid;
  grid-template-columns: 1.4rem minmax(0, 1fr) auto;
  align-items: center;
  gap: .5rem;
  min-height: 3rem;
  padding: .45rem .5rem;
  border: 0;
  border-radius: 0;
  background: transparent;
  text-align: left;
  justify-content: start;
}

.queue-select:hover {
  background: var(--soft);
}

.queue-select:active:not(:disabled) {
  background: var(--soft);
  opacity: .78;
}

.queue-text {
  min-width: 0;
  display: grid;
  gap: .1rem;
}

.queue-text .row-title {
  font-size: .82rem;
  font-weight: 500;
}

.queue-row.active .queue-text .row-title {
  font-weight: 600;
}

.row-sub {
  font-size: .72rem;
  color: var(--muted);
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.remove-btn {
  width: 2.5rem;
  min-width: 2.5rem;
  min-height: 2.5rem;
  padding: .45rem;
  color: var(--muted);
}

.remove-btn:hover {
  color: var(--ink);
}

.remove-btn:active:not(:disabled) {
  background: var(--soft);
  opacity: .78;
}

.remove-btn svg {
  width: .9rem;
  height: .9rem;
}

.reorder-toggle-btn {
  min-height: 2.5rem;
  padding: .35rem .45rem;
  border: 0;
  border-radius: var(--ui-radius, .25rem);
  background: transparent;
  color: var(--muted);
  font-size: .78rem;
  cursor: pointer;
  white-space: nowrap;
}

.reorder-toggle-btn:hover {
  background: var(--soft);
  color: var(--ink);
}

.reorder-toggle-btn.is-active {
  color: var(--ink);
  font-weight: 600;
  text-decoration: underline;
  text-underline-offset: .2em;
}

.reorder-toggle-btn:active {
  background: var(--soft);
  opacity: .78;
}

.reorder-controls {
  display: inline-flex;
  align-items: center;
  gap: .1rem;
  flex-shrink: 0;
}

.reorder-step-btn {
  width: 2.5rem;
  min-width: 2.5rem;
  min-height: 2.5rem;
  color: var(--ink);
}

.reorder-step-btn:active:not(:disabled) {
  background: var(--soft);
  opacity: .78;
}

.reorder-step-btn:disabled {
  opacity: .28;
}

.reorder-step-btn svg {
  width: .9rem;
  height: .9rem;
}

.radio-banner {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: .5rem;
  padding: .35rem 0;
  border-bottom: 1px solid var(--line);
}

.radio-banner-copy {
  display: inline-flex;
  align-items: center;
  gap: .4rem;
  min-width: 0;
  font-size: .78rem;
  color: var(--muted);
}

.radio-banner-copy span {
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.radio-icon {
  width: .9rem;
  height: .9rem;
  flex-shrink: 0;
  color: var(--muted);
}

.radio-icon.is-active {
  color: var(--ink);
}

.radio-stop-btn {
  flex-shrink: 0;
  min-height: 2.5rem;
  padding: .25rem .4rem;
  border: 0;
  border-radius: var(--ui-radius, .25rem);
  background: transparent;
  color: var(--ink);
  font-size: .78rem;
  text-decoration: underline;
  text-underline-offset: .2em;
  cursor: pointer;
  white-space: nowrap;
}

.radio-stop-btn:hover {
  background: var(--soft);
}

.radio-stop-btn:active {
  opacity: .72;
}

.radio-btn {
  min-height: 2.5rem;
  padding: .35rem .5rem;
  font-size: .78rem;
  color: var(--muted);
}

.radio-btn:hover:not(:disabled) {
  background: var(--soft);
  color: var(--ink);
}

.radio-btn:active:not(:disabled) {
  background: var(--soft);
  opacity: .78;
}

.radio-btn svg {
  width: .88rem;
  height: .88rem;
}

.chapters-content {
  display: grid;
  gap: .35rem;
}

.chapters-list {
  display: grid;
  max-height: 22rem;
  overflow-y: auto;
}

.chapter-row {
  display: flex;
  align-items: center;
  gap: .2rem;
  border-left: 2px solid transparent;
  border-bottom: 1px solid var(--line);
}

.chapter-row.active,
.chapter-row.is-looping {
  border-left-color: var(--ink);
}

.chapter-row.active {
  background: var(--soft);
}

.chapter-select {
  flex: 1;
  min-width: 0;
  display: flex;
  align-items: center;
  gap: .55rem;
  min-height: 3rem;
  padding: .45rem .5rem;
  border: 0;
  border-radius: 0;
  background: transparent;
  color: var(--ink);
  font: inherit;
  font-size: .84rem;
  text-align: left;
  cursor: pointer;
}

.chapter-row.active .chapter-select {
  font-weight: 600;
}

.chapter-select:hover {
  background: var(--soft);
}

.chapter-select:active {
  opacity: .72;
}

.chapter-loop-btn {
  display: inline-flex;
  align-items: center;
  justify-content: center;
  width: 2.5rem;
  height: 2.5rem;
  min-width: 2.5rem;
  min-height: 2.5rem;
  padding: 0;
  border: 0;
  border-radius: var(--ui-radius, .25rem);
  background: transparent;
  color: var(--muted);
  opacity: .38;
  cursor: pointer;
  flex-shrink: 0;
  transition: opacity var(--motion-duration) var(--motion-easing), color var(--motion-duration) var(--motion-easing);
}

.chapter-row:hover .chapter-loop-btn,
.chapter-row:focus-within .chapter-loop-btn,
.chapter-loop-btn.is-looping {
  opacity: 1;
}

.chapter-loop-btn:hover,
.chapter-loop-btn.is-looping {
  color: var(--ink);
  background: var(--soft);
}

.chapter-loop-btn:active {
  opacity: .72;
}

.chapter-loop-btn svg {
  width: .92rem;
  height: .92rem;
}

@media (hover: none), (pointer: coarse) {
  .chapter-loop-btn {
    opacity: .55;
  }

  .chapter-loop-btn.is-looping {
    opacity: 1;
  }
}

@media (max-width: 380px) {
  .editorial-tabs {
    gap: .65rem;
  }

  .editorial-tab {
    font-size: .78rem;
  }

  .tab-count {
    display: none;
  }
}

@media (max-width: 600px) {
  .editorial-tab,
  .remove-btn,
  .reorder-toggle-btn,
  .reorder-step-btn,
  .clear-btn,
  .season-enqueue-btn,
  .radio-stop-btn,
  .radio-btn {
    min-height: 2.75rem;
  }

  .season-row,
  .chapter-select {
    min-height: 3.25rem;
  }

  .season-list,
  .chapters-list {
    max-height: none;
  }

  .chapter-loop-btn {
    width: 2.75rem;
    height: 2.75rem;
    min-width: 2.75rem;
    min-height: 2.75rem;
  }

  .list-filter-input {
    min-height: 2.75rem;
  }

  .remove-btn,
  .reorder-step-btn,
  .list-filter-clear {
    width: 2.75rem;
    min-width: 2.75rem;
    min-height: 2.75rem;
  }
}
</style>
