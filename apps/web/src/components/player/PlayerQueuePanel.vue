<script setup lang="ts">
import { computed, nextTick, onMounted, ref, watch } from 'vue'
import { ListPlus, Radio, Repeat, Repeat1, Shuffle, Trash2 } from '@lucide/vue'
import { UiButton, UiIconButton, UiSelect, UiSwitch, type UiOption } from '@/components/ui'
import type { VideoPartModel, VideoSeason, VideoSeasonEpisode } from '@/types/app'
import type { PlayMode, QueueItem } from '@/types/queue'

type QueueSubTab = 'season' | 'parts' | 'queue'

const props = withDefaults(
  defineProps<{
    season?: VideoSeason | null
    activeVideoId?: string
    parts?: VideoPartModel[]
    activePartId?: string
    queueItems: QueueItem[]
    currentQueueIndex: number
    playMode: PlayMode
    autoNext: boolean
    radioActive?: boolean
  }>(),
  {
    season: null,
    activeVideoId: '',
    parts: () => [],
    radioActive: undefined,
  },
)

const emit = defineEmits<{
  selectPart: [partId: string]
  selectQueueItem: [index: number]
  removeQueueItem: [index: number]
  cyclePlayMode: []
  toggleAutoNext: [enabled: boolean]
  clearQueue: []
  selectSeasonEpisode: [episode: VideoSeasonEpisode]
  enqueueSeason: [season: VideoSeason]
  startRadio: []
  stopRadio: []
}>()

const isRadioActive = computed(() => Boolean(props.radioActive))
const canStartRadio = computed(() =>
  Boolean(
    props.activeVideoId ||
      props.queueItems[props.currentQueueIndex]?.videoId ||
      props.queueItems[0]?.videoId,
  ),
)

function handleStartRadio() {
  emit('startRadio')
}

function handleStopRadio() {
  emit('stopRadio')
}

const seasonListRef = ref<HTMLElement>()
const activeTab = ref<QueueSubTab>('season')
const selectedSectionId = ref<number>(0)

watch(
  () => isRadioActive.value,
  (next, prev) => {
    if (!prev && next) {
      activeTab.value = 'queue'
    }
  },
)

const allSeasonEpisodes = computed<VideoSeasonEpisode[]>(() =>
  props.season?.sections.flatMap((section) => section.episodes) ?? [],
)

const hasSeason = computed(() => allSeasonEpisodes.value.length > 0)

const totalSeasonCount = computed(() =>
  props.season ? Math.max(props.season.epCount, allSeasonEpisodes.value.length) : 0,
)

const activeSeasonGlobalIndex = computed(() =>
  props.activeVideoId
    ? allSeasonEpisodes.value.findIndex((ep) => ep.videoId === props.activeVideoId)
    : -1,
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
    label: section.title,
  })),
)

const activeSection = computed(() => {
  const sections = props.season?.sections ?? []
  return sections.find((section) => section.sectionId === selectedSectionId.value) ?? sections[0] ?? null
})

const showSubTabs = computed(
  () => hasSeason.value && (props.parts.length > 1 || props.queueItems.length > 0),
)

const subTabs = computed<Array<{ id: QueueSubTab; label: string; count: number }>>(() => {
  if (!showSubTabs.value) return []
  const items: Array<{ id: QueueSubTab; label: string; count: number }> = [
    { id: 'season', label: '合集', count: totalSeasonCount.value },
  ]
  if (props.parts.length > 1) {
    items.push({ id: 'parts', label: '分 P', count: props.parts.length })
  }
  items.push({ id: 'queue', label: '播放队列', count: props.queueItems.length })
  return items
})

const showSeasonSection = computed(
  () => hasSeason.value && (!showSubTabs.value || activeTab.value === 'season'),
)

const showPartsSection = computed(
  () => props.parts.length > 1 && (!showSubTabs.value || activeTab.value === 'parts'),
)

const showQueueSection = computed(
  () => !hasSeason.value || (showSubTabs.value && activeTab.value === 'queue'),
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
  if (props.activeVideoId) {
    const matched = sections.find((section) =>
      section.episodes.some((ep) => ep.videoId === props.activeVideoId),
    )
    if (matched) {
      selectedSectionId.value = matched.sectionId
      return
    }
  }
  if (!sections.some((section) => section.sectionId === selectedSectionId.value)) {
    selectedSectionId.value = sections[0]!.sectionId
  }
}

function syncDefaultTab() {
  if (!hasSeason.value) {
    activeTab.value = 'queue'
    return
  }
  if (props.queueItems.length > 0 && props.currentQueueIndex >= 0) {
    activeTab.value = 'queue'
  } else {
    activeTab.value = 'season'
  }
}

function scrollActiveEpisodeIntoView() {
  void nextTick(() => {
    const activeEl = seasonListRef.value?.querySelector<HTMLElement>('.season-row.active')
    if (!activeEl || typeof activeEl.scrollIntoView !== 'function') return
    const reduced =
      typeof window !== 'undefined' &&
      typeof window.matchMedia === 'function' &&
      window.matchMedia('(prefers-reduced-motion: reduce)').matches
    activeEl.scrollIntoView({ block: 'nearest', behavior: reduced ? 'auto' : 'smooth' })
  })
}

watch(
  () => [props.season?.seasonId, props.activeVideoId] as const,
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

    <div v-if="isRadioActive" class="radio-banner" data-testid="player-radio-banner">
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
    <div v-else-if="canStartRadio" class="radio-entry-row">
      <button
        type="button"
        class="radio-trigger-btn"
        aria-label="开启相似电台"
        @click="handleStartRadio"
      >
        <Radio class="radio-icon" aria-hidden="true" />
        <span>开启相似电台</span>
      </button>
    </div>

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

      <div ref="seasonListRef" class="item-list season-list" role="listbox" aria-label="合集剧集">
        <button
          v-for="(episode, idx) in activeSection?.episodes ?? []"
          :key="`${episode.epId}-${episode.videoId}`"
          type="button"
          class="season-row"
          :class="{ active: episode.videoId === activeVideoId }"
          role="option"
          :aria-selected="episode.videoId === activeVideoId"
          @click="emit('selectSeasonEpisode', episode)"
        >
          <span class="row-index">{{ formatEpisodeNumber(idx) }}</span>
          <span class="row-title" :title="episode.title">{{ episode.title }}</span>
          <span class="row-duration">{{ formatDuration(episode.durationMs) }}</span>
        </button>
      </div>
    </div>

    <div v-if="parts.length > 1" v-show="showPartsSection" class="section-block">
      <div class="section-header">
        <h3 class="section-title">分 P ({{ parts.length }})</h3>
      </div>
      <div class="item-list" role="listbox" aria-label="分P列表">
        <button
          v-for="(part, idx) in parts"
          :key="part.partId"
          type="button"
          class="list-row"
          :class="{ active: part.partId === activePartId }"
          role="option"
          :aria-selected="part.partId === activePartId"
          @click="emit('selectPart', part.partId)"
        >
          <span class="row-index">P{{ idx + 1 }}</span>
          <span class="row-title">{{ part.label }}</span>
          <span class="row-duration">{{ formatDuration(part.durationMs) }}</span>
        </button>
      </div>
    </div>

    <div v-show="showQueueSection" class="section-block">
      <div class="section-header">
        <h3 class="section-title">播放队列 ({{ queueItems.length }})</h3>
        <button
          v-if="queueItems.length > 0"
          type="button"
          class="clear-link"
          @click="emit('clearQueue')"
        >
          清空
        </button>
      </div>

      <p v-if="!queueItems.length" class="empty-tip">队列为空，可从视频详情或收藏添加。</p>
      <div v-else class="item-list" role="listbox" aria-label="播放队列列表">
        <div
          v-for="(item, index) in queueItems"
          :key="`${item.videoId}-${item.partId}`"
          class="queue-row"
          :class="{ active: index === currentQueueIndex }"
        >
          <button
            type="button"
            class="queue-select"
            role="option"
            :aria-selected="index === currentQueueIndex"
            @click="emit('selectQueueItem', index)"
          >
            <span class="queue-meta">
              <span class="row-title">{{ item.title }}</span>
              <span class="row-sub">{{ item.authorName }} · {{ formatDuration(item.durationMs) }}</span>
            </span>
          </button>
          <UiIconButton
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
  gap: 0.85rem;
  color: var(--ink);
}

.mode-bar {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 0.5rem;
  padding-bottom: 0.75rem;
  border-bottom: 1px solid var(--line);
}

.mode-btn {
  min-height: 2.5rem;
  padding: 0.35rem 0.65rem;
  font-size: 0.78rem;
}

.mode-icon {
  width: 0.95rem;
  height: 0.95rem;
}

.autonext-toggle {
  display: inline-flex;
  align-items: center;
  gap: 0.45rem;
  font-size: 0.78rem;
  color: var(--muted);
}

.sub-tabs {
  display: flex;
  align-items: center;
  gap: 1.1rem;
  border-bottom: 1px solid var(--line);
}

.sub-tab {
  display: inline-flex;
  align-items: center;
  gap: 0.2rem;
  min-height: 2.5rem;
  padding: 0.35rem 0;
  border: 0;
  border-bottom: 2px solid transparent;
  margin-bottom: -1px;
  background: transparent;
  color: var(--muted);
  font: inherit;
  font-size: 0.8rem;
  cursor: pointer;
  white-space: nowrap;
}

.sub-tab:hover {
  color: var(--ink);
}

.sub-tab.active {
  color: var(--ink);
  font-weight: 600;
  border-bottom-color: var(--ink);
}

.sub-tab:active {
  opacity: 0.72;
}

.sub-tab-count {
  font-variant-numeric: tabular-nums;
}

.section-block {
  display: grid;
  gap: 0.45rem;
}

.season-head {
  display: grid;
  gap: 0.45rem;
  padding-bottom: 0.55rem;
  border-bottom: 1px solid var(--line);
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
  font-size: 0.88rem;
  font-weight: 550;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.season-pos {
  flex-shrink: 0;
  color: var(--muted);
  font-size: 0.75rem;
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
  font-size: 0.8rem;
  color: var(--muted);
}

.enqueue-season-btn {
  display: inline-flex;
  align-items: center;
  gap: 0.35rem;
  flex-shrink: 0;
  margin-left: auto;
  min-height: 2.5rem;
  padding: 0 0.45rem;
  border: 0;
  border-radius: 0.25rem;
  background: transparent;
  color: var(--muted);
  font: inherit;
  font-size: 0.78rem;
  cursor: pointer;
  white-space: nowrap;
}

.enqueue-season-btn:hover {
  color: var(--ink);
  background: var(--soft);
}

.enqueue-season-btn:active {
  opacity: 0.72;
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
}

.section-title {
  margin: 0;
  color: var(--muted);
  font-size: 0.76rem;
  font-weight: 500;
}

.clear-link {
  border: 0;
  background: transparent;
  color: var(--muted);
  font: inherit;
  font-size: 0.74rem;
  cursor: pointer;
  min-height: 2.5rem;
  padding: 0 0.35rem;
}

.clear-link:hover {
  color: var(--ink);
}

.empty-tip {
  margin: 0;
  padding: 1rem 0;
  color: var(--muted);
  font-size: 0.8rem;
}

.item-list {
  display: grid;
}

.season-row {
  display: grid;
  grid-template-columns: 1.65rem minmax(0, 1fr) auto;
  align-items: center;
  gap: 0.5rem;
  width: 100%;
  min-height: 3rem;
  padding: 0.45rem 0.5rem;
  border: 0;
  border-bottom: 1px solid var(--line);
  border-left: 2px solid transparent;
  background: transparent;
  color: var(--ink);
  font: inherit;
  font-size: 0.83rem;
  text-align: left;
  cursor: pointer;
}

.season-row:hover {
  background: var(--soft);
}

.season-row.active {
  border-left-color: var(--ink);
  background: var(--soft);
  font-weight: 600;
}

.season-row:active {
  opacity: 0.72;
}

.list-row {
  display: flex;
  align-items: center;
  gap: 0.55rem;
  width: 100%;
  min-height: 3rem;
  padding: 0.45rem 0.4rem;
  border: 0;
  border-bottom: 1px solid var(--line);
  background: transparent;
  color: var(--ink);
  font: inherit;
  font-size: 0.82rem;
  text-align: left;
  cursor: pointer;
}

.list-row:hover {
  background: var(--soft);
}

.list-row.active {
  background: var(--soft);
  font-weight: 600;
}

.list-row:active {
  opacity: 0.72;
}

.row-index {
  color: var(--muted);
  font-size: 0.74rem;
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
  font-size: 0.74rem;
  font-variant-numeric: tabular-nums;
  flex-shrink: 0;
}

.queue-row {
  display: flex;
  align-items: center;
  gap: 0.25rem;
  border-bottom: 1px solid var(--line);
}

.queue-row.active {
  background: var(--soft);
}

.queue-select {
  flex: 1;
  min-width: 0;
  display: flex;
  align-items: center;
  min-height: 3.25rem;
  padding: 0.45rem 0.4rem;
  border: 0;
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
  font-size: 0.72rem;
  font-variant-numeric: tabular-nums;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.remove-btn {
  color: var(--muted);
}

.remove-btn svg {
  width: 0.95rem;
  height: 0.95rem;
}

.radio-banner {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 0.5rem;
  padding: 0.35rem 0;
  border-bottom: 1px solid var(--line);
}

.radio-banner-copy {
  display: inline-flex;
  align-items: center;
  gap: 0.4rem;
  min-width: 0;
  font-size: 0.78rem;
  color: var(--muted);
}

.radio-banner-copy span {
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.radio-icon {
  width: 0.9rem;
  height: 0.9rem;
  flex-shrink: 0;
  color: var(--muted);
}

.radio-icon.is-active {
  color: var(--ink);
}

.radio-stop-btn {
  flex-shrink: 0;
  min-height: 2.5rem;
  padding: 0.25rem 0.4rem;
  border: 0;
  border-radius: 0.25rem;
  background: transparent;
  color: var(--ink);
  font: inherit;
  font-size: 0.78rem;
  text-decoration: underline;
  text-underline-offset: 0.2em;
  cursor: pointer;
  white-space: nowrap;
}

.radio-stop-btn:hover {
  background: var(--soft);
}

.radio-stop-btn:active {
  opacity: 0.72;
}

.radio-entry-row {
  display: flex;
  align-items: center;
  border-bottom: 1px solid var(--line);
  padding-bottom: 0.25rem;
}

.radio-trigger-btn {
  display: inline-flex;
  align-items: center;
  gap: 0.45rem;
  min-height: 2.5rem;
  padding: 0.25rem 0.45rem;
  margin-left: -0.45rem;
  border: 0;
  border-radius: 0.25rem;
  background: transparent;
  color: var(--muted);
  font: inherit;
  font-size: 0.8rem;
  cursor: pointer;
}

.radio-trigger-btn:hover:not(:disabled) {
  background: var(--soft);
  color: var(--ink);
}

.radio-trigger-btn:hover:not(:disabled) .radio-icon {
  color: var(--ink);
}

.radio-trigger-btn:active:not(:disabled) {
  background: var(--soft);
  opacity: 0.72;
}

@media (max-width: 600px) {
  .sub-tab,
  .radio-stop-btn,
  .radio-trigger-btn {
    min-height: 2.75rem;
  }

  .season-row {
    min-height: 3.25rem;
  }
}
</style>
