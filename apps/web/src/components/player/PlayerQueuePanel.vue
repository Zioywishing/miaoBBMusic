<script setup lang="ts">
import { computed, nextTick, onBeforeUnmount, onMounted, ref, watch } from 'vue'
import { ArrowDown, ArrowUp, GripVertical, ListPlus, Repeat, Repeat1, Search, Shuffle, Trash2, X } from '@lucide/vue'
import { UiButton, UiIconButton, UiSelect, UiSwitch, type UiOption } from '@/components/ui'
import { findActiveChapterIndex } from '@/stores/subtitles'
import type { VideoPartModel, VideoSeason, VideoSeasonEpisode } from '@/types/app'
import type { PlayMode, QueueItem } from '@/types/queue'
import type { VideoChapter } from '@/types/subtitles'
import { parsePgcEpId } from '@/utils/bilibiliUrl'
import { scrollElementIntoClosestSurface } from '@/utils/scrollSurface'

type QueueSubTab = 'chapters' | 'season' | 'parts' | 'queue'

const props = withDefaults(
  defineProps<{
    season?: VideoSeason | null
    activeVideoId?: string
    activePgcEpId?: number | null
    parts?: VideoPartModel[]
    activePartId?: string
    queueItems: QueueItem[]
    currentQueueIndex: number
    playMode: PlayMode
    autoNext: boolean
    showVideoChapters?: boolean
    chapters?: VideoChapter[]
    positionMs?: number
    durationMs?: number
    loopA?: number | null
    loopB?: number | null
  }>(),
  {
    season: null,
    activeVideoId: '',
    activePgcEpId: null,
    parts: () => [],
    showVideoChapters: false,
    chapters: () => [],
    positionMs: 0,
    durationMs: 0,
    loopA: null,
    loopB: null,
  },
)

const emit = defineEmits<{
  selectPart: [partId: string]
  selectQueueItem: [index: number]
  removeQueueItem: [index: number]
  moveQueueItem: [fromIndex: number, toIndex: number]
  cyclePlayMode: []
  toggleAutoNext: [enabled: boolean]
  clearQueue: []
  selectSeasonEpisode: [episode: VideoSeasonEpisode]
  enqueueSeason: [season: VideoSeason]
  seek: [ms: number]
  toggleChapterLoop: [chapter: VideoChapter]
}>()

const seasonListRef = ref<HTMLElement>()
const activeTab = ref<QueueSubTab>('season')
const selectedSectionId = ref<number>(0)

const allSeasonEpisodes = computed<VideoSeasonEpisode[]>(() =>
  props.season?.sections.flatMap((section) => section.episodes) ?? [],
)

const hasChapters = computed(() => Boolean(props.showVideoChapters && props.chapters.length > 0))
const hasSeason = computed(() => allSeasonEpisodes.value.length > 0)
const activeChapterIndex = computed(() =>
  hasChapters.value ? findActiveChapterIndex(props.chapters, props.positionMs) : -1,
)

function isChapterLooping(chapter: VideoChapter): boolean {
  if (props.loopA === null || props.loopB === null) return false
  const startMs = Math.max(0, Math.round(chapter.fromMs))
  const rawEnd = Math.max(Math.round(chapter.toMs), startMs + 600)
  const endMs = props.durationMs > 0 ? Math.min(props.durationMs, rawEnd) : rawEnd
  return Math.abs(props.loopA - startMs) <= 250 && Math.abs(props.loopB - endMs) <= 250
}

const totalSeasonCount = computed(() =>
  props.season ? Math.max(props.season.epCount, allSeasonEpisodes.value.length) : 0,
)

const isPgcSeason = computed(() =>
  allSeasonEpisodes.value.some((ep) => Boolean(ep.isPgc)),
)

function isEpisodeActive(episode: VideoSeasonEpisode): boolean {
  if (props.activePgcEpId && props.activePgcEpId > 0 && episode.epId === props.activePgcEpId) {
    return true
  }
  const routeEpId = parsePgcEpId(props.activeVideoId)
  if (routeEpId !== null && episode.epId === routeEpId) {
    return true
  }
  return Boolean(props.activeVideoId && episode.videoId === props.activeVideoId)
}

function formatEpisodeBadge(badge?: string | null): string {
  const trimmed = badge?.trim() ?? ''
  if (!trimmed) return ''
  return trimmed.length > 4 ? trimmed.slice(0, 4) : trimmed
}

const activeSeasonGlobalIndex = computed(() =>
  allSeasonEpisodes.value.findIndex((ep) => isEpisodeActive(ep)),
)

const seasonPositionLabel = computed(() => {
  const total = totalSeasonCount.value
  if (!total) return ''
  const idx = activeSeasonGlobalIndex.value
  return idx >= 0 ? `${idx + 1} / ${total}` : `${total} 集`
})

const sectionOptions = computed<UiOption[]>(() =>
  (props.season?.sections ?? []).map((section) => ({
    value: section.sectionId,
    label: isPgcSeason.value ? `${section.title}（${section.episodes.length}）` : section.title,
  })),
)

const activeSection = computed(() => {
  const sections = props.season?.sections ?? []
  return sections.find((section) => section.sectionId === selectedSectionId.value) ?? sections[0] ?? null
})

const showSubTabs = computed(
  () =>
    (hasChapters.value && (hasSeason.value || props.parts.length > 1 || props.queueItems.length > 0)) ||
    (hasSeason.value && (props.parts.length > 1 || props.queueItems.length > 0)),
)

const subTabs = computed<Array<{ id: QueueSubTab; label: string; count: number }>>(() => {
  if (!showSubTabs.value) return []
  const items: Array<{ id: QueueSubTab; label: string; count: number }> = []
  if (hasChapters.value) {
    items.push({ id: 'chapters', label: '章节', count: props.chapters.length })
  }
  if (hasSeason.value) {
    items.push({ id: 'season', label: isPgcSeason.value ? '选集' : '合集', count: totalSeasonCount.value })
  }
  if (props.parts.length > 1) {
    items.push({ id: 'parts', label: '分 P', count: props.parts.length })
  }
  const compactQueueLabel = items.length >= 3 ? '队列' : '播放队列'
  items.push({ id: 'queue', label: compactQueueLabel, count: props.queueItems.length })
  return items
})

const showChaptersSection = computed(
  () => hasChapters.value && (!showSubTabs.value || activeTab.value === 'chapters'),
)

const showSeasonSection = computed(
  () => hasSeason.value && (!showSubTabs.value || activeTab.value === 'season'),
)

const showPartsSection = computed(
  () => props.parts.length > 1 && (!showSubTabs.value || activeTab.value === 'parts'),
)

const showQueueSection = computed(
  () => (!hasSeason.value && !hasChapters.value) || (showSubTabs.value && activeTab.value === 'queue'),
)

const playModeLabel = computed(() => {
  switch (props.playMode) {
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

function syncSelectedSection() {
  const sections = props.season?.sections ?? []
  if (!sections.length) {
    selectedSectionId.value = 0
    return
  }
  const matched = sections.find((section) =>
    section.episodes.some((ep) => isEpisodeActive(ep)),
  )
  if (matched) {
    selectedSectionId.value = matched.sectionId
    return
  }
  if (!sections.some((section) => section.sectionId === selectedSectionId.value)) {
    selectedSectionId.value = sections[0]!.sectionId
  }
}

function syncDefaultTab() {
  if (!hasSeason.value && !hasChapters.value) {
    activeTab.value = 'queue'
    return
  }
  if (props.queueItems.length > 0 && props.currentQueueIndex >= 0) {
    activeTab.value = 'queue'
  } else if (hasChapters.value && !hasSeason.value) {
    activeTab.value = 'chapters'
  } else if (hasSeason.value) {
    activeTab.value = 'season'
  } else {
    activeTab.value = 'chapters'
  }
}

watch(
  subTabs,
  (tabs) => {
    if (!tabs.length) return
    if (!tabs.some((tab) => tab.id === activeTab.value)) {
      activeTab.value = tabs[0]!.id
    }
  },
  { immediate: true },
)

function scrollActiveEpisodeIntoView() {
  void nextTick(() => {
    const activeEl = seasonListRef.value?.querySelector<HTMLElement>('.season-row.active')
    if (!activeEl) return
    const reduced =
      typeof window !== 'undefined' &&
      typeof window.matchMedia === 'function' &&
      window.matchMedia('(prefers-reduced-motion: reduce)').matches
    scrollElementIntoClosestSurface(activeEl, { block: 'nearest', behavior: reduced ? 'auto' : 'smooth' })
  })
}

watch(
  () => [props.season?.seasonId, props.activeVideoId, props.activePgcEpId] as const,
  () => {
    syncSelectedSection()
    if (showSeasonSection.value) scrollActiveEpisodeIntoView()
  },
  { immediate: true },
)

watch(
  () => props.season?.seasonId,
  () => {
    syncDefaultTab()
  },
  { immediate: true },
)

watch(
  () => [selectedSectionId.value, activeTab.value] as const,
  () => {
    if (showSeasonSection.value) scrollActiveEpisodeIntoView()
  },
)

onMounted(() => {
  if (showSeasonSection.value) scrollActiveEpisodeIntoView()
})

function onSelectSection(value: string | number) {
  const next = Number(value)
  if (Number.isFinite(next)) {
    selectedSectionId.value = next
  }
}

function formatDuration(ms: number): string {
  const safe = Math.max(0, Math.floor(ms / 1000))
  const m = Math.floor(safe / 60)
  const s = safe % 60
  return `${m}:${String(s).padStart(2, '0')}`
}

function formatEpisodeNumber(index: number): string {
  return String(index + 1).padStart(2, '0')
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

const activeSectionEpisodes = computed<VideoSeasonEpisode[]>(() => activeSection.value?.episodes ?? [])
const showSeasonFilter = computed(() => activeSectionEpisodes.value.length >= LIST_FILTER_THRESHOLD)
const showPartsFilter = computed(() => props.parts.length >= LIST_FILTER_THRESHOLD)

const filteredSeasonEpisodes = computed<Array<{ episode: VideoSeasonEpisode; originalIndex: number }>>(() => {
  const list = activeSectionEpisodes.value
  const q = showSeasonFilter.value ? seasonFilter.value.trim().toLowerCase() : ''
  if (!q) return list.map((episode, originalIndex) => ({ episode, originalIndex }))
  const matched: Array<{ episode: VideoSeasonEpisode; originalIndex: number }> = []
  for (let originalIndex = 0; originalIndex < list.length; originalIndex++) {
    const episode = list[originalIndex]!
    const num = String(originalIndex + 1)
    const padded = formatEpisodeNumber(originalIndex)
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

const filteredParts = computed<Array<{ part: VideoPartModel; originalIndex: number }>>(() => {
  const list = props.parts
  const q = showPartsFilter.value ? partsFilter.value.trim().toLowerCase() : ''
  if (!q) return list.map((part, originalIndex) => ({ part, originalIndex }))
  const matched: Array<{ part: VideoPartModel; originalIndex: number }> = []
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
  () => [props.activeVideoId, props.activePartId] as const,
  () => {
    partsFilter.value = ''
    chaptersFilter.value = ''
  },
)

const FINE_POINTER_QUERY = '(hover: hover) and (pointer: fine)'
const queueListRef = ref<HTMLElement>()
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

const canReorderQueue = computed(() => props.queueItems.length > 1)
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

function requestQueueMove(fromIndex: number, toIndex: number, keepRowFocus = false) {
  const len = props.queueItems.length
  if (fromIndex < 0 || fromIndex >= len || toIndex < 0 || toIndex >= len || fromIndex === toIndex) {
    return
  }
  emit('moveQueueItem', fromIndex, toIndex)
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
  to = Math.max(0, Math.min(to, props.queueItems.length - 1))
  if (from !== to) {
    requestQueueMove(from, to)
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
    if (index > 0) requestQueueMove(index, index - 1, true)
  } else if (event.key === 'ArrowDown') {
    event.preventDefault()
    event.stopPropagation()
    if (index < props.queueItems.length - 1) requestQueueMove(index, index + 1, true)
  }
}

watch(
  () => props.queueItems.length,
  (len) => {
    if (len <= 1) {
      reordering.value = false
      resetDragState()
    }
  },
)

watch(
  () => showQueueSection.value,
  (visible) => {
    if (!visible) {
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
  <section class="queue-panel" aria-label="播放队列">
    <header class="mode-bar">
      <UiButton class="mode-btn" aria-label="切换播放模式" @click="emit('cyclePlayMode')">
        <Repeat1 v-if="playMode === 'single'" class="mode-icon" />
        <Shuffle v-else-if="playMode === 'shuffle'" class="mode-icon" />
        <Repeat v-else class="mode-icon" />
        <span>{{ playModeLabel }}</span>
      </UiButton>
      <label class="autonext-toggle">
        <span>自动连播</span>
        <UiSwitch
          :model-value="autoNext"
          aria-label="自动连播"
          @update:model-value="emit('toggleAutoNext', $event)"
        />
      </label>
    </header>

    <nav v-if="showSubTabs" class="sub-tabs" role="tablist" aria-label="选集与队列切换">
      <button
        v-for="tab in subTabs"
        :key="tab.id"
        type="button"
        role="tab"
        class="sub-tab"
        :class="{ active: activeTab === tab.id }"
        :aria-selected="activeTab === tab.id"
        @click="activeTab = tab.id"
      >
        <span>{{ tab.label }}</span>
        <span class="sub-tab-count">({{ tab.count }})</span>
      </button>
    </nav>

    <div v-if="hasChapters" v-show="showChaptersSection" class="section-block" data-testid="player-chapters-section">
      <div class="section-header">
        <h3 class="section-title">视频章节 ({{ chapters.length }})</h3>
      </div>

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
      <div v-else class="item-list" role="list" aria-label="视频章节列表">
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
            <span class="row-duration">{{ formatDuration(chapter.fromMs) }}</span>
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

    <div v-if="hasSeason && season" v-show="showSeasonSection" class="section-block season-block">
      <div class="season-head">
        <div class="season-title-row">
          <h3 class="season-title" :title="season.title">{{ season.title }}</h3>
          <span class="season-pos">{{ seasonPositionLabel }}</span>
        </div>
        <div class="season-controls">
          <UiSelect
            v-if="season.sections.length > 1"
            class="section-select"
            aria-label="合集分节"
            :model-value="selectedSectionId"
            :items="sectionOptions"
            @update:model-value="onSelectSection"
          />
          <button
            type="button"
            class="enqueue-season-btn"
            aria-label="合集加入队列"
            @click="emit('enqueueSeason', season)"
          >
            <ListPlus class="enqueue-icon" aria-hidden="true" />
            <span>加入队列</span>
          </button>
        </div>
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
      <div v-else ref="seasonListRef" class="item-list season-list" role="listbox" aria-label="合集剧集">
        <button
          v-for="{ episode, originalIndex } in filteredSeasonEpisodes"
          :key="`${episode.epId}-${episode.videoId}`"
          type="button"
          class="season-row"
          :class="{ active: isEpisodeActive(episode) }"
          role="option"
          :aria-selected="isEpisodeActive(episode)"
          @click="emit('selectSeasonEpisode', episode)"
        >
          <span class="row-index">{{ formatEpisodeNumber(originalIndex) }}</span>
          <span class="row-title" :title="episode.title">{{ episode.title }}</span>
          <span class="row-tail">
            <span
              v-if="formatEpisodeBadge(episode.badge)"
              class="episode-badge"
              data-testid="episode-badge"
            >
              {{ formatEpisodeBadge(episode.badge) }}
            </span>
            <span v-if="episode.durationMs > 0" class="row-duration">{{ formatDuration(episode.durationMs) }}</span>
          </span>
        </button>
      </div>
    </div>

    <div v-if="parts.length > 1" v-show="showPartsSection" class="section-block">
      <div class="section-header">
        <h3 class="section-title">分 P ({{ parts.length }})</h3>
      </div>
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
      <div v-else class="item-list" role="listbox" aria-label="分P列表">
        <button
          v-for="{ part, originalIndex } in filteredParts"
          :key="part.partId"
          type="button"
          class="list-row"
          :class="{ active: part.partId === activePartId }"
          role="option"
          :aria-selected="part.partId === activePartId"
          @click="emit('selectPart', part.partId)"
        >
          <span class="row-index">P{{ originalIndex + 1 }}</span>
          <span class="row-title">{{ part.label }}</span>
          <span class="row-duration">{{ formatDuration(part.durationMs) }}</span>
        </button>
      </div>
    </div>

    <div v-show="showQueueSection" class="section-block">
      <div class="section-header">
        <h3 class="section-title">播放队列 ({{ queueItems.length }})</h3>
        <div v-if="queueItems.length > 0" class="section-actions">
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
          <button
            v-if="!reordering"
            type="button"
            class="clear-link"
            @click="emit('clearQueue')"
          >
            清空
          </button>
        </div>
      </div>

      <span class="sr-only" aria-live="polite" role="status">{{ liveAnnouncement }}</span>

      <p v-if="!queueItems.length" class="empty-tip">队列为空，可从视频详情或收藏添加。</p>
      <div v-else ref="queueListRef" class="item-list" role="listbox" aria-label="播放队列列表">
        <div
          v-for="(item, index) in queueItems"
          :key="`${item.videoId}-${item.partId}`"
          class="queue-row"
          :class="{
            active: index === currentQueueIndex,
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
            role="option"
            :aria-selected="index === currentQueueIndex"
            @click="emit('selectQueueItem', index)"
            @keydown="onQueueRowKeydown(index, $event)"
          >
            <span class="queue-meta">
              <span class="row-title">{{ item.title }}</span>
              <span class="row-sub">{{ item.authorName }} · {{ formatDuration(item.durationMs) }}</span>
            </span>
          </button>
          <div v-if="reordering" class="reorder-controls">
            <UiIconButton
              class="reorder-step-btn"
              :aria-label="`上移 ${item.title}`"
              :disabled="index === 0"
              @click="requestQueueMove(index, index - 1)"
            >
              <ArrowUp />
            </UiIconButton>
            <UiIconButton
              class="reorder-step-btn"
              :aria-label="`下移 ${item.title}`"
              :disabled="index === queueItems.length - 1"
              @click="requestQueueMove(index, index + 1)"
            >
              <ArrowDown />
            </UiIconButton>
          </div>
          <UiIconButton
            v-else
            class="remove-btn"
            aria-label="移出队列"
            @click="emit('removeQueueItem', index)"
          >
            <Trash2 />
          </UiIconButton>
        </div>
      </div>
    </div>
  </section>
</template>

<style scoped>
.queue-panel {
  display: grid;
  gap: 0.875rem;
  color: var(--ink);
}

.mode-bar {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 0.5rem;
  padding: 0.35rem 0.75rem 0.35rem 0.45rem;
  border: 1px solid var(--border-subtle);
  border-radius: var(--radius-md, 12px);
  background: var(--surface-2);
}

.mode-btn {
  min-height: 2.125rem;
  padding: 0.25rem 0.75rem;
  font-size: var(--text-meta, 0.8125rem);
  background: var(--surface-1);
  border-color: var(--border-subtle);
}

.mode-icon {
  width: 0.95rem;
  height: 0.95rem;
}

.autonext-toggle {
  display: inline-flex;
  align-items: center;
  gap: 0.5rem;
  font-size: var(--text-meta, 0.8125rem);
  color: var(--ink-secondary);
}

.sub-tabs {
  display: flex;
  align-items: center;
  gap: 0.2rem;
  padding: 0.2rem;
  border: 1px solid var(--border-subtle);
  border-radius: var(--radius-pill, 999px);
  background: var(--surface-2);
}

.sub-tab {
  flex: 1 1 auto;
  display: inline-flex;
  align-items: center;
  justify-content: center;
  gap: 0.25rem;
  min-width: 0;
  min-height: 2.125rem;
  padding: 0.25rem 0.65rem;
  border: 1px solid transparent;
  border-radius: var(--radius-pill, 999px);
  background: transparent;
  color: var(--muted);
  font: inherit;
  font-size: var(--text-meta, 0.8125rem);
  font-weight: 500;
  cursor: pointer;
  white-space: nowrap;
  transition:
    background var(--motion-duration) var(--motion-easing),
    color var(--motion-duration) var(--motion-easing),
    border-color var(--motion-duration) var(--motion-easing);
}

.sub-tab:hover:not(.active) {
  color: var(--ink);
}

.sub-tab.active {
  background: var(--surface-1);
  border-color: var(--border-subtle);
  color: var(--ink);
  font-weight: 600;
  box-shadow: var(--shadow-sm);
}

:root[data-appearance="dark"] .sub-tab.active,
.plugin-panel .sub-tab.active {
  background: var(--surface-3);
  border-color: var(--border-strong);
  box-shadow: none;
}

@media (prefers-color-scheme: dark) {
  :root[data-appearance="system"] .sub-tab.active {
    background: var(--surface-3);
    border-color: var(--border-strong);
    box-shadow: none;
  }
}

.sub-tab:active {
  opacity: 0.78;
}

.sub-tab-count {
  font-size: var(--text-micro, 0.75rem);
  font-variant-numeric: tabular-nums;
  color: var(--muted);
}

.sub-tab.active .sub-tab-count {
  color: var(--ink-secondary);
}

.section-block {
  display: grid;
  gap: 0.5rem;
}

.season-head {
  display: grid;
  gap: 0.5rem;
  padding: 0.75rem;
  border: 1px solid var(--border-subtle);
  border-radius: var(--radius-md, 12px);
  background: var(--surface-2);
}

.season-title-row {
  display: flex;
  align-items: baseline;
  justify-content: space-between;
  gap: 0.65rem;
  min-width: 0;
}

.season-title {
  margin: 0;
  min-width: 0;
  flex: 1;
  color: var(--ink);
  font-size: var(--text-body, 0.875rem);
  font-weight: 600;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.season-pos {
  flex-shrink: 0;
  color: var(--muted);
  font-size: var(--text-micro, 0.75rem);
  font-variant-numeric: tabular-nums;
}

.season-controls {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 0.5rem;
  min-width: 0;
}

.section-select {
  flex: 1;
  min-width: 0;
  font-size: var(--text-meta, 0.8125rem);
  color: var(--ink);
}

.enqueue-season-btn {
  display: inline-flex;
  align-items: center;
  gap: 0.35rem;
  flex-shrink: 0;
  margin-left: auto;
  min-height: 2.125rem;
  padding: 0 0.75rem;
  border: 1px solid var(--border-subtle);
  border-radius: var(--radius-pill, 999px);
  background: var(--surface-1);
  color: var(--ink);
  font: inherit;
  font-size: var(--text-micro, 0.75rem);
  font-weight: 500;
  cursor: pointer;
  white-space: nowrap;
  transition: background var(--motion-duration) var(--motion-easing), border-color var(--motion-duration) var(--motion-easing);
}

.enqueue-season-btn:hover {
  background: var(--surface-hover);
  border-color: var(--border-strong);
}

.enqueue-season-btn:active {
  opacity: 0.76;
}

.enqueue-icon {
  width: 0.9rem;
  height: 0.9rem;
}

.section-header {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 0.5rem;
  padding: 0 0.2rem;
}

.section-title {
  margin: 0;
  color: var(--muted);
  font-size: var(--text-micro, 0.75rem);
  font-weight: 500;
  font-variant-numeric: tabular-nums;
}

.clear-link {
  border: 0;
  border-radius: var(--radius-pill, 999px);
  background: transparent;
  color: var(--muted);
  font: inherit;
  font-size: var(--text-micro, 0.75rem);
  font-weight: 500;
  cursor: pointer;
  min-height: 2rem;
  padding: 0 0.65rem;
  transition: background var(--motion-duration) var(--motion-easing), color var(--motion-duration) var(--motion-easing);
}

.clear-link:hover {
  background: var(--danger-soft);
  color: var(--danger);
}

.list-filter-row {
  display: flex;
  align-items: center;
  gap: 0.4rem;
  min-width: 0;
  padding: 0 0.2rem 0 0.85rem;
  border: 1px solid var(--border-subtle);
  border-radius: var(--radius-pill, 999px);
  background: var(--surface-2);
  transition: border-color var(--motion-duration) var(--motion-easing);
}

.list-filter-row:focus-within {
  border-color: var(--border-strong);
}

.list-filter-icon {
  width: 0.9rem;
  height: 0.9rem;
  color: var(--muted);
  flex-shrink: 0;
}

.list-filter-input {
  flex: 1;
  min-width: 0;
  min-height: 2.25rem;
  padding: 0.25rem 0;
  border: 0;
  background: transparent;
  color: var(--ink);
  font: inherit;
  font-size: var(--text-meta, 0.8125rem);
}

.list-filter-input:focus {
  outline: none;
}

.list-filter-input::placeholder {
  color: var(--ink-tertiary, var(--muted));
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
  transition: background var(--motion-duration) var(--motion-easing), color var(--motion-duration) var(--motion-easing);
}

.list-filter-clear:hover {
  background: var(--surface-hover);
  color: var(--ink);
}

.list-filter-clear:active {
  opacity: 0.74;
}

.list-filter-clear svg {
  width: 0.85rem;
  height: 0.85rem;
}

.filter-empty {
  margin: 0;
  padding: 1.25rem 0;
  color: var(--muted);
  font-size: var(--text-meta, 0.8125rem);
  text-align: center;
}

.empty-tip {
  margin: 0;
  padding: 1rem 0.85rem;
  border: 1px solid var(--border-subtle);
  border-radius: var(--radius-md, 12px);
  background: var(--surface-2);
  color: var(--muted);
  font-size: var(--text-meta, 0.8125rem);
  text-align: center;
}

.item-list {
  display: grid;
  gap: 0.2rem;
}

.season-row {
  display: grid;
  grid-template-columns: 1.75rem minmax(0, 1fr) auto;
  align-items: center;
  gap: 0.5rem;
  width: 100%;
  min-height: 2.875rem;
  padding: 0.45rem 0.7rem;
  border: 1px solid transparent;
  border-radius: var(--radius-sm, 10px);
  background: transparent;
  color: var(--ink);
  font: inherit;
  font-size: var(--text-meta, 0.8125rem);
  text-align: left;
  cursor: pointer;
  transition: background var(--motion-duration) var(--motion-easing), border-color var(--motion-duration) var(--motion-easing);
}

.season-row:hover {
  background: var(--surface-2);
}

.season-row.active {
  background: var(--surface-2);
  border-color: var(--border-strong);
  font-weight: 600;
}

.season-row:active {
  opacity: 0.76;
}

.row-tail {
  display: inline-flex;
  align-items: center;
  gap: 0.4rem;
  flex-shrink: 0;
}

.episode-badge {
  display: inline-flex;
  align-items: center;
  flex-shrink: 0;
  padding: 0.08rem 0.4rem;
  border-radius: var(--radius-xs, 6px);
  background: var(--surface-2);
  border: 1px solid var(--border-subtle);
  color: var(--muted);
  font-size: 0.6875rem;
  font-weight: 500;
  line-height: 1.35;
  white-space: nowrap;
}

.season-row.active .episode-badge {
  background: var(--surface-1);
  color: var(--ink-secondary);
}

:global(.plugin-panel) .episode-badge {
  background: rgba(255, 255, 255, 0.07);
  border-color: rgba(255, 255, 255, 0.10);
  color: rgba(242, 243, 245, 0.66);
}

.list-row {
  display: flex;
  align-items: center;
  gap: 0.55rem;
  width: 100%;
  min-height: 2.875rem;
  padding: 0.45rem 0.7rem;
  border: 1px solid transparent;
  border-radius: var(--radius-sm, 10px);
  background: transparent;
  color: var(--ink);
  font: inherit;
  font-size: var(--text-meta, 0.8125rem);
  text-align: left;
  cursor: pointer;
  transition: background var(--motion-duration) var(--motion-easing), border-color var(--motion-duration) var(--motion-easing);
}

.list-row:hover {
  background: var(--surface-2);
}

.list-row.active {
  background: var(--surface-2);
  border-color: var(--border-strong);
  font-weight: 600;
}

.list-row:active {
  opacity: 0.76;
}

.row-index {
  color: var(--muted);
  font-size: var(--text-micro, 0.75rem);
  font-variant-numeric: tabular-nums;
  flex-shrink: 0;
}

.row-title {
  flex: 1;
  min-width: 0;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.row-duration {
  color: var(--muted);
  font-size: var(--text-micro, 0.75rem);
  font-variant-numeric: tabular-nums;
  flex-shrink: 0;
}

.queue-row {
  display: flex;
  align-items: center;
  gap: 0.2rem;
  padding: 0.125rem 0.25rem 0.125rem 0.35rem;
  border: 1px solid transparent;
  border-radius: var(--radius-sm, 10px);
  transition: background var(--motion-duration) var(--motion-easing), border-color var(--motion-duration) var(--motion-easing);
}

.queue-row:hover {
  background: var(--surface-2);
}

.queue-row.active {
  background: var(--surface-2);
  border-color: var(--border-strong);
}

.queue-row.active .row-title {
  font-weight: 600;
}

.queue-select {
  flex: 1;
  min-width: 0;
  display: flex;
  align-items: center;
  min-height: 3rem;
  padding: 0.35rem 0.4rem;
  border: 0;
  border-radius: 8px;
  background: transparent;
  color: inherit;
  font: inherit;
  text-align: left;
  cursor: pointer;
}

.queue-meta {
  display: grid;
  gap: 0.15rem;
  min-width: 0;
  width: 100%;
}

.row-sub {
  color: var(--muted);
  font-size: var(--text-micro, 0.75rem);
  font-variant-numeric: tabular-nums;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.remove-btn {
  width: 2.25rem;
  min-width: 2.25rem;
  min-height: 2.25rem;
  border-radius: var(--radius-pill, 999px);
  color: var(--muted);
}

.remove-btn:hover:not(:disabled) {
  background: var(--danger-soft);
  color: var(--danger);
}

.remove-btn svg {
  width: 0.95rem;
  height: 0.95rem;
}

.section-actions {
  display: inline-flex;
  align-items: center;
  gap: 0.25rem;
}

.reorder-toggle-btn {
  border: 1px solid transparent;
  border-radius: var(--radius-pill, 999px);
  background: transparent;
  color: var(--muted);
  font: inherit;
  font-size: var(--text-micro, 0.75rem);
  font-weight: 500;
  cursor: pointer;
  min-height: 2rem;
  padding: 0 0.65rem;
  white-space: nowrap;
  transition: background var(--motion-duration) var(--motion-easing), color var(--motion-duration) var(--motion-easing);
}

.reorder-toggle-btn:hover {
  background: var(--surface-2);
  color: var(--ink);
}

.reorder-toggle-btn.is-active {
  background: var(--cta-bg);
  color: var(--cta-ink);
  font-weight: 600;
}

.reorder-toggle-btn:active {
  opacity: 0.78;
}

.queue-row.is-dragging {
  opacity: 0.45;
}

.queue-row.is-drop-before {
  box-shadow: inset 0 2px 0 0 var(--cta-bg);
}

.queue-row.is-drop-after {
  box-shadow: inset 0 -2px 0 0 var(--cta-bg);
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
  transition: opacity var(--motion-duration, 150ms) var(--motion-easing, ease);
}

.drag-handle svg {
  width: 0.9rem;
  height: 0.9rem;
}

@media (hover: hover) and (pointer: fine) {
  .drag-handle {
    display: inline-flex;
  }

  .queue-row:hover .drag-handle,
  .queue-row:focus-within .drag-handle,
  .queue-row.is-dragging .drag-handle {
    opacity: 0.65;
  }

  .queue-row.is-dragging .drag-handle {
    cursor: grabbing;
    opacity: 1;
  }
}

.reorder-controls {
  display: inline-flex;
  align-items: center;
  gap: 0.125rem;
  flex-shrink: 0;
}

.reorder-step-btn {
  width: 2.25rem;
  min-width: 2.25rem;
  min-height: 2.25rem;
  border-radius: var(--radius-pill, 999px);
  color: var(--ink);
}

.reorder-step-btn:active:not(:disabled) {
  background: var(--surface-hover);
  opacity: 0.74;
}

.reorder-step-btn:disabled {
  opacity: 0.28;
}

.reorder-step-btn svg {
  width: 0.95rem;
  height: 0.95rem;
}

.chapter-row {
  display: flex;
  align-items: center;
  gap: 0.2rem;
  padding: 0.125rem 0.25rem 0.125rem 0.35rem;
  border: 1px solid transparent;
  border-radius: var(--radius-sm, 10px);
  transition: background var(--motion-duration) var(--motion-easing), border-color var(--motion-duration) var(--motion-easing);
}

.chapter-row:hover {
  background: var(--surface-2);
}

.chapter-row.active,
.chapter-row.is-looping {
  background: var(--surface-2);
  border-color: var(--border-strong);
}

.chapter-select {
  flex: 1;
  min-width: 0;
  display: flex;
  align-items: center;
  gap: 0.55rem;
  min-height: 2.75rem;
  padding: 0.35rem 0.4rem;
  border: 0;
  border-radius: 8px;
  background: transparent;
  color: var(--ink);
  font: inherit;
  font-size: var(--text-meta, 0.8125rem);
  text-align: left;
  cursor: pointer;
}

.chapter-row.active .chapter-select {
  font-weight: 600;
}

.chapter-select:active {
  opacity: 0.74;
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
  opacity: 0.42;
  cursor: pointer;
  flex-shrink: 0;
  transition: opacity var(--motion-duration) var(--motion-easing), color var(--motion-duration) var(--motion-easing), background var(--motion-duration) var(--motion-easing);
}

.chapter-row:hover .chapter-loop-btn,
.chapter-row:focus-within .chapter-loop-btn,
.chapter-loop-btn.is-looping {
  opacity: 1;
}

.chapter-loop-btn:hover,
.chapter-loop-btn.is-looping {
  color: var(--ink);
  background: var(--surface-hover);
}

.chapter-loop-btn:active {
  opacity: 0.74;
}

.chapter-loop-btn svg {
  width: 0.92rem;
  height: 0.92rem;
}

.sub-tab:focus-visible,
.enqueue-season-btn:focus-visible,
.clear-link:focus-visible,
.reorder-toggle-btn:focus-visible,
.list-filter-clear:focus-visible,
.season-row:focus-visible,
.list-row:focus-visible,
.queue-select:focus-visible,
.chapter-select:focus-visible,
.chapter-loop-btn:focus-visible {
  outline: 2px solid var(--focus);
  outline-offset: 2px;
}

@media (hover: none), (pointer: coarse) {
  .chapter-loop-btn {
    opacity: 0.62;
  }

  .chapter-loop-btn.is-looping {
    opacity: 1;
  }
}

@media (max-width: 380px) {
  .sub-tab {
    padding: 0.25rem 0.4rem;
    font-size: var(--text-micro, 0.75rem);
  }

  .sub-tab-count {
    display: none;
  }
}

@media (max-width: 600px), (pointer: coarse) {
  .sub-tab,
  .reorder-toggle-btn,
  .clear-link,
  .enqueue-season-btn {
    min-height: 2.5rem;
  }

  .list-filter-input {
    min-height: 2.75rem;
  }

  .reorder-step-btn,
  .remove-btn,
  .list-filter-clear,
  .chapter-loop-btn {
    width: 2.75rem;
    height: 2.75rem;
    min-width: 2.75rem;
    min-height: 2.75rem;
  }

  .season-row,
  .chapter-select {
    min-height: 3.125rem;
  }
}
</style>
