<script setup lang="ts">
import { computed, watch } from 'vue'
import LoopPanel from '@/components/player/LoopPanel.vue'
import SleepTimerPanel from '@/components/player/SleepTimerPanel.vue'
import SubtitleLyricsPanel from '@/components/subtitles/SubtitleLyricsPanel.vue'
import type { SleepTimerMode, SleepTimerPreset } from '@/stores/sleepTimer'
import type { SubtitleLoadStatus } from '@/stores/subtitles'
import type { PracticeStudioTab } from '@/types/app'
import type { PracticeBookmark } from '@/types/bookmarks'
import type { SubtitleCue, SubtitleTrack } from '@/types/subtitles'

interface StudioTabItem {
  id: PracticeStudioTab
  label: string
  activeDot: boolean
}

const props = withDefaults(
  defineProps<{
    modelValue: PracticeStudioTab
    showSubtitles?: boolean
    activePluginCount?: number
    pluginDetail?: boolean
    loopA: number | null
    loopB: number | null
    loopCount: number
    positionMs: number
    durationMs: number
    rate: number
    bookmarks?: PracticeBookmark[]
    bookmarksLoading?: boolean
    bookmarkSaving?: boolean
    bookmarkError?: string
    subtitleTracks?: SubtitleTrack[]
    subtitleCues?: SubtitleCue[]
    subtitleActiveTrackId?: string | null
    subtitleStatus?: SubtitleLoadStatus
    subtitleCuesStatus?: SubtitleLoadStatus
    subtitleNeedLogin?: boolean
    subtitleEnabled?: boolean
    subtitleError?: string
    activeCueIndex?: number
    subtitleSecondaryTrackId?: string | null
    subtitleSecondaryCues?: SubtitleCue[]
    subtitleSecondaryCuesStatus?: SubtitleLoadStatus
    subtitleOffsetMs?: number
    sleepMode?: SleepTimerMode
    sleepPreset?: SleepTimerPreset
    sleepFormattedRemaining?: string
    sleepFading?: boolean
    queueLength?: number
  }>(),
  {
    showSubtitles: false,
    activePluginCount: 0,
    pluginDetail: false,
    bookmarks: () => [],
    bookmarksLoading: false,
    bookmarkSaving: false,
    bookmarkError: '',
    subtitleTracks: () => [],
    subtitleCues: () => [],
    subtitleActiveTrackId: null,
    subtitleStatus: 'idle',
    subtitleCuesStatus: 'idle',
    subtitleNeedLogin: false,
    subtitleEnabled: false,
    subtitleError: '',
    activeCueIndex: -1,
    subtitleSecondaryTrackId: null,
    subtitleSecondaryCues: () => [],
    subtitleSecondaryCuesStatus: 'idle',
    subtitleOffsetMs: 0,
    sleepMode: 'off',
    sleepPreset: 0,
    sleepFormattedRemaining: '',
    sleepFading: false,
    queueLength: 0,
  },
)

const emit = defineEmits<{
  'update:modelValue': [tab: PracticeStudioTab]
  setA: []
  setB: []
  clearLoop: []
  nudgeA: [deltaMs: number]
  nudgeB: [deltaMs: number]
  rate: [value: number]
  saveBookmark: [label: string]
  applyBookmark: [bookmark: PracticeBookmark]
  removeBookmark: [id: string]
  selectSubtitleTrack: [trackId: string | null]
  selectSecondarySubtitleTrack: [trackId: string | null]
  stepSubtitleOffset: [deltaMs: number]
  resetSubtitleOffset: []
  retrySubtitles: []
  login: []
  seek: [positionMs: number]
  toggleCueLoop: [cue: SubtitleCue]
  selectSleepPreset: [preset: SleepTimerPreset]
}>()

const loopActive = computed(
  () => props.loopA !== null && props.loopB !== null && props.loopB > props.loopA,
)

const visibleTabs = computed<StudioTabItem[]>(() => {
  const list: StudioTabItem[] = [
    { id: 'plugins', label: '插件', activeDot: props.activePluginCount > 0 },
    { id: 'loop', label: '循环', activeDot: loopActive.value },
  ]
  if (props.showSubtitles) {
    list.push({
      id: 'lyrics',
      label: '歌词',
      activeDot: Boolean(props.subtitleEnabled && props.subtitleActiveTrackId),
    })
  }
  list.push({ id: 'sleep', label: '定时', activeDot: props.sleepMode !== 'off' })
  return list
})

const resolvedTab = computed<PracticeStudioTab>(() => {
  if (props.modelValue === 'lyrics' && !props.showSubtitles) return 'plugins'
  return props.modelValue
})

watch(
  () => [props.showSubtitles, props.modelValue] as const,
  ([show, current]) => {
    if (!show && current === 'lyrics') {
      emit('update:modelValue', 'plugins')
    }
  },
  { immediate: true },
)

function selectTab(tab: PracticeStudioTab) {
  if (tab === 'lyrics' && !props.showSubtitles) return
  emit('update:modelValue', tab)
}

function onTabKeydown(event: KeyboardEvent, index: number) {
  const tabs = visibleTabs.value
  if (!tabs.length) return
  if (event.key === 'ArrowRight') {
    event.preventDefault()
    event.stopPropagation()
    const next = tabs[(index + 1) % tabs.length]!
    selectTab(next.id)
  } else if (event.key === 'ArrowLeft') {
    event.preventDefault()
    event.stopPropagation()
    const prev = tabs[(index - 1 + tabs.length) % tabs.length]!
    selectTab(prev.id)
  }
}


</script>

<template>
  <section class="practice-studio" aria-label="唱练与工具">
    <nav class="studio-tabs" role="tablist" aria-label="唱练工具切换">
      <button
        v-for="(tab, idx) in visibleTabs"
        :key="tab.id"
        type="button"
        role="tab"
        class="studio-tab"
        :class="{ active: resolvedTab === tab.id }"
        :aria-selected="resolvedTab === tab.id"
        :data-studio-tab="tab.id"
        @click="selectTab(tab.id)"
        @keydown="onTabKeydown($event, idx)"
      >
        <span>{{ tab.label }}</span>
        <span v-if="tab.activeDot" class="tab-dot" aria-hidden="true" />
      </button>
    </nav>

    <div class="studio-body" role="tabpanel">
      <div
        v-if="resolvedTab === 'plugins'"
        class="studio-plugins-pane"
        :class="{ 'is-detail': pluginDetail }"
      >
        <div v-show="!pluginDetail" :inert="pluginDetail" :aria-hidden="pluginDetail">
          <slot name="plugins" />
        </div>
        <div v-if="pluginDetail" class="studio-plugin-detail">
          <slot name="plugin-detail" />
        </div>
      </div>

      <LoopPanel
        v-else-if="resolvedTab === 'loop'"
        :loop-a="loopA"
        :loop-b="loopB"
        :loop-count="loopCount"
        :position-ms="positionMs"
        :duration-ms="durationMs"
        :rate="rate"
        :bookmarks="bookmarks"
        :bookmarks-loading="bookmarksLoading"
        :bookmark-saving="bookmarkSaving"
        :bookmark-error="bookmarkError"
        @set-a="emit('setA')"
        @set-b="emit('setB')"
        @clear="emit('clearLoop')"
        @nudge-a="emit('nudgeA', $event)"
        @nudge-b="emit('nudgeB', $event)"
        @rate="emit('rate', $event)"
        @save-bookmark="emit('saveBookmark', $event)"
        @apply-bookmark="emit('applyBookmark', $event)"
        @remove-bookmark="emit('removeBookmark', $event)"
      />

      <div v-else-if="resolvedTab === 'lyrics' && showSubtitles" class="studio-lyrics-pane">
        <slot name="lyrics">
          <SubtitleLyricsPanel
            compact
            controlled
            :show-subtitles="showSubtitles"
            :position-ms="positionMs"
            :duration-ms="durationMs"
            :loop-a="loopA"
            :loop-b="loopB"
            :subtitle-tracks="subtitleTracks"
            :subtitle-cues="subtitleCues"
            :subtitle-active-track-id="subtitleActiveTrackId"
            :subtitle-status="subtitleStatus"
            :subtitle-cues-status="subtitleCuesStatus"
            :subtitle-need-login="subtitleNeedLogin"
            :subtitle-enabled="subtitleEnabled"
            :subtitle-error="subtitleError"
            :active-cue-index-prop="activeCueIndex"
            :subtitle-secondary-track-id="subtitleSecondaryTrackId"
            :subtitle-secondary-cues="subtitleSecondaryCues"
            :subtitle-secondary-cues-status="subtitleSecondaryCuesStatus"
            :subtitle-offset-ms="subtitleOffsetMs"
            @select-track="emit('selectSubtitleTrack', $event)"
            @select-secondary-track="emit('selectSecondarySubtitleTrack', $event)"
            @step-offset="emit('stepSubtitleOffset', $event)"
            @reset-offset="emit('resetSubtitleOffset')"
            @retry="emit('retrySubtitles')"
            @go-login="emit('login')"
            @seek="emit('seek', $event)"
            @toggle-cue-loop="emit('toggleCueLoop', $event)"
          />
        </slot>
      </div>

      <SleepTimerPanel
        v-else-if="resolvedTab === 'sleep'"
        :mode="sleepMode"
        :preset="sleepPreset"
        :formatted-remaining="sleepFormattedRemaining"
        :fading="sleepFading"
        :queue-length="queueLength"
        @select="emit('selectSleepPreset', $event)"
      />
    </div>
  </section>
</template>

<style scoped>
.practice-studio {
  display: grid;
  gap: 0.9rem;
  color: var(--ink);
}

.studio-tabs {
  display: flex;
  align-items: stretch;
  border-bottom: 1px solid var(--line);
}

.studio-tab {
  position: relative;
  flex: 1;
  display: inline-flex;
  align-items: center;
  justify-content: center;
  gap: 0.3rem;
  min-width: 0;
  min-height: 2.5rem;
  padding: 0.35rem 0.25rem;
  border: 0;
  border-bottom: 1.5px solid transparent;
  margin-bottom: -1px;
  background: transparent;
  color: var(--muted);
  font: inherit;
  font-size: 0.82rem;
  font-weight: 500;
  white-space: nowrap;
  cursor: pointer;
  transition: color var(--motion-duration, 0.14s) var(--motion-easing, ease);
}

.studio-tab:hover {
  color: var(--ink);
}

.studio-tab.active {
  color: #ffffff;
  font-weight: 600;
  border-bottom-color: #ffffff;
}

.studio-tab:active {
  opacity: 0.72;
}

.studio-tab:focus-visible {
  outline: 2px solid var(--focus);
  outline-offset: -2px;
}

.tab-dot {
  width: 4px;
  height: 4px;
  border-radius: 50%;
  background: #ffffff;
  flex-shrink: 0;
}

.studio-body {
  min-width: 0;
}

.studio-plugins-pane,
.studio-plugin-detail,
.studio-lyrics-pane {
  display: grid;
  gap: 0.75rem;
}

.subtitle-track-strip {
  display: flex;
  flex-wrap: wrap;
  gap: 0.4rem;
  padding-bottom: 0.55rem;
  border-bottom: 1px solid var(--line);
}

.track-chip {
  display: inline-flex;
  align-items: center;
  gap: 0.28rem;
  min-height: 2.5rem;
  padding: 0 0.6rem;
  border: 1px solid var(--line);
  border-radius: 0.25rem;
  background: transparent;
  color: var(--muted);
  font: inherit;
  font-size: 0.76rem;
  cursor: pointer;
}

.track-chip:hover {
  color: var(--ink);
  background: var(--soft);
}

.track-chip.active {
  border-color: #ffffff;
  background: #ffffff;
  color: #111111;
  font-weight: 600;
}

.track-chip:active {
  opacity: 0.72;
}

.track-ai {
  font-size: 0.65rem;
  opacity: 0.75;
}

.subtitle-empty {
  display: grid;
  justify-items: start;
  gap: 0.65rem;
  padding: 0.5rem 0;
  font-size: 0.8rem;
  color: var(--muted);
}

.subtitle-empty p,
.subtitle-empty-line {
  margin: 0;
  font-size: 0.8rem;
  color: var(--muted);
  line-height: 1.5;
}

.studio-pill-btn {
  min-height: 2.5rem;
  padding: 0 0.75rem;
  border: 1px solid rgba(255, 255, 255, 0.24);
  border-radius: 0.25rem;
  background: transparent;
  color: #f5f5f5;
  font: inherit;
  font-size: 0.78rem;
  cursor: pointer;
}

.studio-pill-btn.primary {
  background: #ffffff;
  border-color: #ffffff;
  color: #111111;
  font-weight: 600;
}

.subtitle-cue-list {
  display: grid;
}

.subtitle-cue-row {
  display: flex;
  align-items: center;
  gap: 0.25rem;
  border-bottom: 1px solid var(--line);
  border-left: 2px solid transparent;
}

.subtitle-cue-row.is-active {
  border-left-color: #ffffff;
  background: var(--soft);
}

.subtitle-cue-row.is-looping {
  border-left-color: rgba(255, 255, 255, 0.7);
}

.cue-seek-btn {
  flex: 1;
  min-width: 0;
  display: grid;
  grid-template-columns: 2.75rem minmax(0, 1fr);
  align-items: baseline;
  gap: 0.45rem;
  min-height: 2.75rem;
  padding: 0.45rem 0.4rem;
  border: 0;
  background: transparent;
  color: var(--ink);
  font: inherit;
  font-size: 0.8rem;
  text-align: left;
  cursor: pointer;
}

.cue-seek-btn:hover {
  background: var(--soft);
}

.cue-seek-btn:active {
  opacity: 0.72;
}

.cue-time {
  color: var(--muted);
  font-size: 0.72rem;
  font-variant-numeric: tabular-nums;
}

.cue-text {
  min-width: 0;
  line-height: 1.45;
  overflow-wrap: anywhere;
}

.cue-loop-btn {
  display: inline-flex;
  align-items: center;
  justify-content: center;
  width: 2.5rem;
  height: 2.5rem;
  min-width: 2.5rem;
  border: 0;
  border-radius: 0.25rem;
  background: transparent;
  color: var(--muted);
  cursor: pointer;
  flex-shrink: 0;
}

.cue-loop-btn:hover {
  color: #ffffff;
  background: var(--soft);
}

.cue-loop-btn[aria-pressed='true'] {
  color: #ffffff;
}

.cue-loop-btn svg {
  width: 0.9rem;
  height: 0.9rem;
}

@media (max-width: 600px) {
  .studio-tab {
    min-height: 2.75rem;
  }

  .cue-loop-btn {
    width: 2.75rem;
    height: 2.75rem;
    min-width: 2.75rem;
  }
}
</style>
