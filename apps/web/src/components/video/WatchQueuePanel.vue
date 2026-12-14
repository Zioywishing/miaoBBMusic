<script setup lang="ts">
import { computed, nextTick, onBeforeUnmount, onMounted, ref, watch } from 'vue'
import { ArrowDown, ArrowUp, GripVertical, ListOrdered, ListPlus, Repeat, Repeat1, Search, Shuffle, X } from '@lucide/vue'
import { UiButton, UiEmptyState, UiIconButton, UiSelect, type UiOption } from '@/components/ui'
import { useServices } from '@/services/context'
import { useMediaStore } from '@/stores/media'
import { usePlayerStore } from '@/stores/player'
import { useQueueStore } from '@/stores/queue'
import { useSettingsStore } from '@/stores/settings'
import { findActiveChapterIndex, type SubtitleLoopRange } from '@/stores/subtitles'
import type { PgcSeasonRef, VideoSeasonEpisodeModel, VideoSeasonModel } from '@/types/app'
import type { PlayMode, QueueItem } from '@/types/queue'
import type { VideoChapter } from '@/types/subtitles'
import { parsePgcEpId } from '@/utils/bilibiliUrl'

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
    activePgcEpId?: number | null
    isPgc?: boolean
    pgcSeasons?: PgcSeasonRef[]
    activePgcSeasonId?: number | null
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
    activePgcEpId: null,
    isPgc: false,
    pgcSeasons: () => [],
    activePgcSeasonId: null,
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
  selectPgcSeason: [season: PgcSeasonRef]
  seek: [ms: number]
  toggleChapterLoop: [chapter: VideoChapter]
}>()

const services = useServices()
const mediaStore = useMediaStore()
const playerStore = usePlayerStore()
const queueStore = useQueueStore()
const settingsStore = useSettingsStore()

const seasonListRef = ref<HTMLElement | null>(null)
const pgcSeasonRailRef = ref<HTMLElement | null>(null)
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
const hasPgcSeasonSwitcher = computed(() =>
  Boolean(props.isPgc && (props.pgcSeasons?.length ?? 0) > 1),
)
const hasSeason = computed(() =>
  Boolean((props.season && flattenedEpisodes.value.length > 0) || hasPgcSeasonSwitcher.value),
)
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

const isPgcSeason = computed(
  () => props.isPgc || flattenedEpisodes.value.some((ep) => Boolean(ep.isPgc)),
)

function isEpisodeActive(episode: VideoSeasonEpisodeModel): boolean {
  if (props.activePgcEpId && props.activePgcEpId > 0 && episode.epId === props.activePgcEpId) {
    return true
  }
  const routeEpId = parsePgcEpId(props.videoId)
  if (routeEpId !== null && episode.epId === routeEpId) {
    return true
  }
  return Boolean(episode.videoId && episode.videoId === props.videoId)
}

function formatEpisodeBadge(badge?: string | null): string {
  const trimmed = badge?.trim() ?? ''
  if (!trimmed) return ''
  return trimmed.length > 4 ? trimmed.slice(0, 4) : trimmed
}

watch(
  [() => props.season, () => props.videoId, () => props.activePgcEpId] as const,
  ([season]) => {
    if (!season || !season.sections.length) {
      selectedSectionId.value = 0
      return
    }
    const matchingSection = season.sections.find((section) =>
      section.episodes.some((ep) => isEpisodeActive(ep)),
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
  flattenedEpisodes.value.findIndex((ep) => isEpisodeActive(ep)),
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
  [effectiveTab, selectedSectionId, () => props.videoId, () => props.activePgcEpId] as const,
  ([tab]) => {
    if (tab !== 'season') return
    void nextTick(() => {
      const container = seasonListRef.value
      if (!container) return
      const activeRow = container.querySelector<HTMLElement>('.season-row.active')
      if (!activeRow) return
      if (container.scrollHeight <= container.clientHeight) return
      const containerRect = container.getBoundingClientRect()
      const rowRect = activeRow.getBoundingClientRect()
      const rowTopInContainer = rowRect.top - containerRect.top + container.scrollTop
      const rowBottomInContainer = rowTopInContainer + rowRect.height
      const viewTop = container.scrollTop
      const viewBottom = viewTop + container.clientHeight
      if (rowTopInContainer >= viewTop && rowBottomInContainer <= viewBottom) return
      const maxScroll = Math.max(0, container.scrollHeight - container.clientHeight)
      const targetTop = Math.max(
        0,
        Math.min(maxScroll, rowTopInContainer - (container.clientHeight - rowRect.height) / 2),
      )
      const reducedMotion =
        typeof window !== 'undefined' &&
        typeof window.matchMedia === 'function' &&
        window.matchMedia('(prefers-reduced-motion: reduce)').matches
      if (typeof container.scrollTo === 'function') {
        container.scrollTo({
          top: targetTop,
          behavior: reducedMotion ? 'auto' : 'smooth',
        })
      } else {
        container.scrollTop = targetTop
      }
    })
  },
  { immediate: true },
)

function handleSelectPgcSeason(seasonRef: PgcSeasonRef) {
  if (!seasonRef.seasonId || seasonRef.seasonId === props.activePgcSeasonId) return
  emit('selectPgcSeason', seasonRef)
}

function alignActivePgcSeasonPill() {
  const rail = pgcSeasonRailRef.value
  if (!rail || !hasPgcSeasonSwitcher.value) return
  const activeId = props.activePgcSeasonId
  if (!activeId) return
  const activeBtn = rail.querySelector<HTMLElement>(
    `[data-testid="pgc-season-pill"][data-season-id="${activeId}"]`,
  )
  if (!activeBtn) return
  const railWidth = rail.clientWidth
  const maxScroll = Math.max(0, rail.scrollWidth - railWidth)
  if (railWidth <= 0 || maxScroll <= 0) return
  const fadeGuardPx = 24
  const btnLeft = activeBtn.offsetLeft
  const btnRight = btnLeft + activeBtn.offsetWidth
  const desiredCenter = btnLeft - (railWidth - fadeGuardPx - activeBtn.offsetWidth) / 2
  const minScrollForRight = btnRight - (railWidth - fadeGuardPx)
  const clamped = Math.max(
    0,
    Math.min(maxScroll, Math.max(desiredCenter, minScrollForRight)),
  )
  rail.scrollLeft = clamped
}

onMounted(() => {
  void nextTick(alignActivePgcSeasonPill)
})

watch(
  [() => props.activePgcSeasonId, () => props.pgcSeasons?.length ?? 0, effectiveTab],
  () => {
    void nextTick(alignActivePgcSeasonPill)
  },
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
  const mediaKey = episode.isPgc && episode.epId > 0 ? `ep${episode.epId}` : episode.videoId
  if (episode.coverId) {
    mediaStore.remember({
      mediaKey,
      title: episode.title,
      authorName: props.authorName,
      coverUrl: episode.coverId,
    })
  }
  emit('selectSeasonEpisode', episode)
}

function handleEnqueueSeason() {
  const episodes = isPgcSeason.value
    ? (activeSection.value?.episodes ?? flattenedEpisodes.value)
    : flattenedEpisodes.value
  if (!episodes.length) return
  const items: QueueItem[] = episodes.map((ep) => ({
    videoId: ep.isPgc && ep.epId > 0 ? `ep${ep.epId}` : ep.videoId,
    partId: ep.partId,
    title: ep.title,
    authorName: props.authorName,
    coverId: ep.coverId,
    durationMs: ep.durationMs,
  }))
  queueStore.enqueueAll(items)
  seasonQueueFeedback.value = `已将${isPgcSeason.value ? '选集' : '合集'} ${episodes.length} 集加入队列`
  if (seasonFeedbackTimer) clearTimeout(seasonFeedbackTimer)
  seasonFeedbackTimer = setTimeout(() => {
    seasonQueueFeedback.value = ''
    seasonFeedbackTimer = null
  }, 2200)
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
      <div v-if="showToggle" class="editorial-tabs" role="tablist" aria-label="切换章节、合集、分P与播放队列" data-scroll-surface="x">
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
          {{ isPgcSeason ? '选集' : '合集' }} <span class="tab-count">{{ totalSeasonCount }}</span>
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
      <div v-else class="chapters-list" role="list" aria-label="视频章节列表" data-scroll-surface="y">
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

    <div v-else-if="effectiveTab === 'season' && (season || hasPgcSeasonSwitcher)" class="season-content" aria-label="视频合集">
      <nav
        v-if="hasPgcSeasonSwitcher"
        ref="pgcSeasonRailRef"
        class="pgc-season-switcher"
        aria-label="切换系列季数"
        data-scroll-surface="x"
        data-testid="pgc-season-switcher"
        data-no-pull-refresh="true"
      >
        <button
          v-for="item in pgcSeasons"
          :key="item.seasonId"
          type="button"
          class="pgc-season-pill"
          :class="{ 'is-current': item.seasonId === activePgcSeasonId }"
          :disabled="item.seasonId === activePgcSeasonId"
          :aria-current="item.seasonId === activePgcSeasonId ? 'page' : undefined"
          data-testid="pgc-season-pill"
          :data-season-id="item.seasonId"
          :title="item.seasonTitle"
          @click="handleSelectPgcSeason(item)"
        >
          <span class="pgc-season-label">{{ item.seasonTitle }}</span>
        </button>
      </nav>

      <div v-if="season" class="season-header">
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
      <div v-else ref="seasonListRef" class="season-list" aria-label="合集剧集列表" data-scroll-surface="y">
        <button
          v-for="{ episode, originalIndex } in filteredSeasonEpisodes"
          :key="`${episode.epId}-${episode.videoId}`"
          type="button"
          class="season-row"
          :class="{ active: isEpisodeActive(episode) }"
          :aria-label="`播放${isPgcSeason ? '剧集' : '合集'} ${episode.title}`"
          :aria-current="isEpisodeActive(episode) ? 'true' : undefined"
          @click="handleSelectEpisode(episode)"
        >
          <span class="row-index">{{ formatEpisodeIndex(originalIndex) }}</span>
          <span class="row-title" :title="episode.title">{{ episode.title }}</span>
          <span v-if="formatEpisodeBadge(episode.badge) || episode.durationMs > 0" class="row-tail">
            <span
              v-if="formatEpisodeBadge(episode.badge)"
              class="episode-badge"
              data-testid="episode-badge"
            >
              {{ formatEpisodeBadge(episode.badge) }}
            </span>
            <span v-if="episode.durationMs > 0" class="row-time">{{ formatDuration(episode.durationMs) }}</span>
          </span>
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
      <div v-else class="parts-list" aria-label="分 P 列表" data-scroll-surface="y">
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

      <ul v-if="hasQueue" ref="queueListRef" class="queue-list" data-scroll-surface="y">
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
  grid-template-columns: minmax(0, 1fr);
  min-width: 0;
  gap: .625rem;
  padding-bottom: .75rem;
  border-bottom: 1px solid var(--border-subtle);
}

.panel-header {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: .5rem;
  padding-bottom: .35rem;
  border-bottom: 1px solid var(--border-subtle);
}

.panel-header h2 {
  margin: 0;
  font-size: var(--text-body, .875rem);
  font-weight: 600;
  color: var(--ink);
  padding: .2rem 0;
}

.panel-count {
  font-size: var(--text-micro, .75rem);
  color: var(--muted);
  font-variant-numeric: tabular-nums;
}

.editorial-tabs {
  display: flex;
  align-items: center;
  gap: .25rem;
  min-width: 0;
  overflow-x: auto;
  overflow-y: clip;
  scrollbar-width: none;
}

.editorial-tabs::-webkit-scrollbar {
  display: none;
}

.editorial-tab {
  position: relative;
  display: inline-flex;
  align-items: center;
  gap: .3rem;
  min-height: 2rem;
  padding: .3rem .75rem;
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

.editorial-tab:hover {
  background: var(--surface-2);
  color: var(--ink);
}

.editorial-tab:active:not(:disabled) {
  opacity: .76;
}

.editorial-tab.is-active {
  background: var(--surface-2);
  color: var(--ink);
  font-weight: 600;
}

.tab-count {
  font-size: .72rem;
  color: var(--muted);
  font-variant-numeric: tabular-nums;
}

.season-content,
.parts-content,
.queue-content,
.chapters-content {
  display: grid;
  grid-template-columns: minmax(0, 1fr);
  min-width: 0;
  gap: .45rem;
}

.pgc-season-switcher {
  display: flex;
  align-items: center;
  gap: 0.35rem;
  min-width: 0;
  max-width: 100%;
  overflow-x: auto;
  overflow-y: clip;
  overscroll-behavior-x: contain;
  scrollbar-width: none;
  padding: 0.1rem 1.5rem 0.55rem 0;
  border-bottom: 1px solid var(--border-subtle);
  -webkit-mask-image: linear-gradient(to right, #000 0%, #000 calc(100% - 1.5rem), transparent 100%);
  mask-image: linear-gradient(to right, #000 0%, #000 calc(100% - 1.5rem), transparent 100%);
}

.pgc-season-switcher::-webkit-scrollbar {
  display: none;
}

.pgc-season-pill {
  display: inline-flex;
  align-items: center;
  justify-content: center;
  flex: 0 0 auto;
  max-width: 9.5rem;
  min-height: 2rem;
  padding: 0 0.75rem;
  border-radius: var(--radius-pill, 999px);
  border: 1px solid var(--border-subtle);
  background: var(--surface-2);
  color: var(--ink-secondary);
  font-size: 0.78rem;
  font-weight: 500;
  overflow: clip;
  cursor: pointer;
  transition:
    background var(--motion-duration) var(--motion-easing),
    border-color var(--motion-duration) var(--motion-easing),
    color var(--motion-duration) var(--motion-easing);
}

.pgc-season-label {
  display: block;
  min-width: 0;
  max-width: 100%;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.pgc-season-pill:hover:not(:disabled) {
  background: var(--surface-hover);
  border-color: var(--border-strong);
  color: var(--ink);
}

.pgc-season-pill:focus-visible {
  outline: 2px solid var(--focus);
  outline-offset: 2px;
}

.pgc-season-pill.is-current,
.pgc-season-pill.is-current:disabled {
  opacity: 1;
  background: var(--cta-bg);
  color: var(--cta-ink);
  border-color: transparent;
  font-weight: 600;
  cursor: default;
}

@media (max-width: 600px), (pointer: coarse) {
  .pgc-season-pill {
    min-height: 2.75rem;
  }
}

.season-header {
  display: grid;
  gap: .35rem;
  padding-bottom: .35rem;
  border-bottom: 1px solid var(--border-subtle);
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
  font-size: var(--text-body, .875rem);
  font-weight: 600;
  color: var(--ink);
}

.season-pos {
  flex-shrink: 0;
  font-size: var(--text-micro, .75rem);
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
  min-height: 2.25rem;
  font-size: var(--text-meta, .8125rem);
  color: var(--ink-secondary);
}

.season-section-spacer {
  flex: 1 1 auto;
}

.season-enqueue-btn {
  flex-shrink: 0;
  min-height: 2.25rem;
  padding: .3rem .7rem;
  font-size: var(--text-micro, .75rem);
  color: var(--ink-secondary);
}

.season-enqueue-btn:hover:not(:disabled) {
  background: var(--surface-2);
  color: var(--ink);
}

.season-enqueue-btn svg {
  width: .9rem;
  height: .9rem;
}

.season-feedback {
  margin: 0;
  font-size: var(--text-micro, .75rem);
  color: var(--muted);
}

/* ── Rounded Surface-2 Pill Filter Bar (Zero bare underline inputs) ── */
.list-filter-row {
  display: flex;
  align-items: center;
  gap: .4rem;
  min-width: 0;
  min-height: 2.25rem;
  padding: 0 .25rem 0 .75rem;
  border: 1px solid var(--border-subtle);
  border-radius: var(--radius-pill, 999px);
  background: var(--surface-2);
  transition:
    border-color var(--motion-duration) var(--motion-easing),
    background var(--motion-duration) var(--motion-easing);
}

.list-filter-row:focus-within {
  border-color: var(--focus);
  background: var(--surface-1);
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
  min-height: 2.125rem;
  padding: .25rem 0;
  border: 0;
  border-radius: 0;
  background: transparent;
  color: var(--ink);
  font: inherit;
  font-size: var(--text-meta, .8125rem);
}

.list-filter-input:focus {
  outline: none;
}

.list-filter-input::placeholder {
  color: var(--ink-tertiary);
}

.list-filter-clear {
  display: inline-flex;
  align-items: center;
  justify-content: center;
  width: 2rem;
  min-width: 2rem;
  min-height: 2rem;
  padding: 0;
  border: 0;
  border-radius: var(--radius-pill, 999px);
  background: transparent;
  color: var(--muted);
  cursor: pointer;
  flex-shrink: 0;
}

.list-filter-clear:hover {
  background: var(--surface-hover);
  color: var(--ink);
}

.list-filter-clear svg {
  width: .85rem;
  height: .85rem;
}

.filter-empty {
  margin: 0;
  padding: 1.25rem 0;
  color: var(--muted);
  font-size: var(--text-meta, .8125rem);
  text-align: center;
}

.season-list,
.parts-list,
.chapters-list,
.queue-list {
  display: grid;
  gap: .2rem;
  max-height: 20rem;
  overflow-y: auto;
  overflow-x: clip;
  overscroll-behavior: contain;
  margin: 0;
  padding: 0;
  list-style: none;
}

/* ── Rounded Surface-2 Active Rows (Zero harsh 1px cages / 2px bars) ─ */
.season-row,
.part-row {
  width: 100%;
  min-height: 2.75rem;
  display: grid;
  grid-template-columns: 1.65rem minmax(0, 1fr) auto;
  align-items: center;
  text-align: left;
  justify-content: start;
  gap: .5rem;
  padding: .45rem .65rem;
  border: 1px solid transparent;
  border-radius: var(--radius-sm, 10px);
  background: transparent;
  color: var(--ink-secondary);
  font-size: var(--text-meta, .8125rem);
  cursor: pointer;
  transition:
    background var(--motion-duration) var(--motion-easing),
    border-color var(--motion-duration) var(--motion-easing),
    color var(--motion-duration) var(--motion-easing),
    opacity var(--motion-duration) var(--motion-easing);
}

.season-row:hover:not(:disabled),
.part-row:hover:not(:disabled) {
  background: var(--surface-2);
  color: var(--ink);
}

.season-row:active:not(:disabled),
.part-row:active:not(:disabled) {
  background: var(--surface-hover);
  opacity: .78;
}

.season-row.active,
.part-row.active {
  background: var(--surface-2);
  border-color: var(--border-subtle);
  color: var(--ink);
  font-weight: 600;
}

.season-row.active .row-index,
.part-row.active .row-index,
.queue-row.active .row-index,
.chapter-row.active .row-index {
  color: var(--accent);
  font-weight: 600;
}

.row-tail {
  display: inline-flex;
  align-items: center;
  gap: .4rem;
  flex-shrink: 0;
}

.episode-badge {
  display: inline-flex;
  align-items: center;
  flex-shrink: 0;
  padding: .08rem .4rem;
  border-radius: var(--radius-xs, 6px);
  background: var(--surface-2);
  border: 1px solid var(--border-subtle);
  color: var(--muted);
  font-size: .6875rem;
  font-weight: 500;
  line-height: 1.35;
  white-space: nowrap;
}

.season-row.active .episode-badge {
  background: var(--surface-1);
  color: var(--ink-secondary);
}

.row-index {
  color: var(--muted);
  font-size: var(--text-micro, .75rem);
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

.queue-toolbar {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: .5rem;
  padding-bottom: .3rem;
  border-bottom: 1px solid var(--border-subtle);
}

.queue-progress {
  font-size: var(--text-micro, .75rem);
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
  min-height: 2.25rem;
  padding: .3rem .6rem;
  font-size: var(--text-micro, .75rem);
  color: var(--muted);
}

.mode-btn:hover:not(:disabled),
.clear-btn:hover:not(:disabled) {
  background: var(--surface-2);
  color: var(--ink);
}

.mode-btn svg {
  width: .9rem;
  height: .9rem;
}

.mode-error {
  font-size: var(--text-micro, .75rem);
  color: var(--danger);
}

.queue-row {
  display: flex;
  align-items: center;
  border: 1px solid transparent;
  border-radius: var(--radius-sm, 10px);
  transition:
    background var(--motion-duration) var(--motion-easing),
    border-color var(--motion-duration) var(--motion-easing);
}

.queue-row:hover {
  background: var(--surface-2);
}

.queue-row.active {
  background: var(--surface-2);
  border-color: var(--border-subtle);
}

.queue-row.is-dragging {
  opacity: .45;
}

.queue-row.is-drop-before {
  box-shadow: inset 0 2px 0 0 var(--accent);
}

.queue-row.is-drop-after {
  box-shadow: inset 0 -2px 0 0 var(--accent);
}

.drag-handle {
  display: none;
  align-items: center;
  justify-content: center;
  width: 1.25rem;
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
  min-height: 2.85rem;
  padding: .4rem .55rem;
  border: 0;
  border-radius: var(--radius-sm, 10px);
  background: transparent;
  color: var(--ink);
  text-align: left;
  justify-content: start;
  cursor: pointer;
}

.queue-select:active:not(:disabled) {
  opacity: .78;
}

.queue-text {
  min-width: 0;
  display: grid;
  gap: .1rem;
}

.queue-text .row-title {
  font-size: var(--text-meta, .8125rem);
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
  width: 2.25rem;
  min-width: 2.25rem;
  min-height: 2.25rem;
  padding: .4rem;
  color: var(--muted);
}

.remove-btn:hover {
  color: var(--ink);
}

.remove-btn svg {
  width: .9rem;
  height: .9rem;
}

.reorder-toggle-btn {
  min-height: 2.25rem;
  padding: .3rem .65rem;
  border: 0;
  border-radius: var(--radius-pill, 999px);
  background: transparent;
  color: var(--muted);
  font-size: var(--text-micro, .75rem);
  cursor: pointer;
  white-space: nowrap;
}

.reorder-toggle-btn:hover {
  background: var(--surface-2);
  color: var(--ink);
}

.reorder-toggle-btn.is-active {
  background: var(--surface-2);
  color: var(--ink);
  font-weight: 600;
}

.reorder-controls {
  display: inline-flex;
  align-items: center;
  gap: .1rem;
  flex-shrink: 0;
}

.reorder-step-btn {
  width: 2.25rem;
  min-width: 2.25rem;
  min-height: 2.25rem;
  color: var(--ink);
}

.reorder-step-btn:disabled {
  opacity: .28;
}

.reorder-step-btn svg {
  width: .9rem;
  height: .9rem;
}

.chapter-row {
  display: flex;
  align-items: center;
  gap: .2rem;
  border: 1px solid transparent;
  border-radius: var(--radius-sm, 10px);
  transition:
    background var(--motion-duration) var(--motion-easing),
    border-color var(--motion-duration) var(--motion-easing);
}

.chapter-row:hover {
  background: var(--surface-2);
}

.chapter-row.active {
  background: var(--surface-2);
  border-color: var(--border-subtle);
}

.chapter-row.is-looping {
  background: var(--accent-soft);
  border-color: var(--accent-border);
}

.chapter-select {
  flex: 1;
  min-width: 0;
  display: flex;
  align-items: center;
  gap: .55rem;
  min-height: 2.75rem;
  padding: .4rem .6rem;
  border: 0;
  border-radius: var(--radius-sm, 10px);
  background: transparent;
  color: var(--ink-secondary);
  font: inherit;
  font-size: var(--text-meta, .8125rem);
  text-align: left;
  cursor: pointer;
}

.chapter-row.active .chapter-select,
.chapter-row:hover .chapter-select {
  color: var(--ink);
}

.chapter-row.active .chapter-select {
  font-weight: 600;
}

.chapter-loop-btn {
  display: inline-flex;
  align-items: center;
  justify-content: center;
  width: 2.25rem;
  height: 2.25rem;
  min-width: 2.25rem;
  min-height: 2.25rem;
  padding: 0;
  border: 0;
  border-radius: var(--radius-pill, 999px);
  background: transparent;
  color: var(--muted);
  opacity: .38;
  cursor: pointer;
  flex-shrink: 0;
  transition:
    opacity var(--motion-duration) var(--motion-easing),
    color var(--motion-duration) var(--motion-easing),
    background var(--motion-duration) var(--motion-easing);
}

.chapter-row:hover .chapter-loop-btn,
.chapter-row:focus-within .chapter-loop-btn,
.chapter-loop-btn.is-looping {
  opacity: 1;
}

.chapter-loop-btn:hover {
  color: var(--ink);
  background: var(--surface-hover);
}

.chapter-loop-btn.is-looping {
  color: var(--accent);
  background: transparent;
}

.chapter-loop-btn svg {
  width: .92rem;
  height: .92rem;
}

@media (hover: none), (pointer: coarse) {
  .chapter-loop-btn {
    opacity: .65;
  }

  .chapter-loop-btn.is-looping {
    opacity: 1;
  }
}

@media (max-width: 380px) {
  .editorial-tab {
    padding: .3rem .55rem;
    font-size: .78rem;
  }

  .tab-count {
    display: none;
  }
}

@media (max-width: 600px), (pointer: coarse) {
  .editorial-tab,
  .remove-btn,
  .reorder-toggle-btn,
  .reorder-step-btn,
  .clear-btn,
  .season-enqueue-btn,
  .mode-btn {
    min-height: 2.75rem;
  }

  .season-row,
  .part-row,
  .chapter-select {
    min-height: 3rem;
  }

  .season-list,
  .chapters-list {
    max-height: none;
  }

  .chapter-loop-btn,
  .remove-btn,
  .reorder-step-btn,
  .list-filter-clear {
    width: 2.75rem;
    height: 2.75rem;
    min-width: 2.75rem;
    min-height: 2.75rem;
  }

  .list-filter-row,
  .list-filter-input {
    min-height: 2.75rem;
  }
}
</style>
