<script setup lang="ts">
import { computed, watch } from 'vue'
import { Repeat } from '@lucide/vue'
import LoopPanel from '@/components/player/LoopPanel.vue'
import SleepTimerPanel from '@/components/player/SleepTimerPanel.vue'
import { UiSkeleton } from '@/components/ui'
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
    sleepMode?: SleepTimerMode
    sleepPreset?: SleepTimerPreset
    sleepFormattedRemaining?: string
    sleepFading?: boolean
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
    sleepMode: 'off',
    sleepPreset: 0,
    sleepFormattedRemaining: '',
    sleepFading: false,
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

function formatTime(ms: number): string {
  const safe = Math.max(0, Math.floor(ms / 1000))
  return `${Math.floor(safe / 60)}:${String(safe % 60).padStart(2, '0')}`
}

function isCueLooping(cue: SubtitleCue): boolean {
  if (props.loopA === null || props.loopB === null) return false
  const startMs = Math.max(0, Math.round(cue.fromMs - 200))
  const rawEnd = Math.max(Math.round(cue.toMs + 200), startMs + 600)
  const endMs = props.durationMs > 0 ? Math.min(props.durationMs, rawEnd) : rawEnd
  return Math.abs(props.loopA - startMs) <= 50 && Math.abs(props.loopB - endMs) <= 50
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
          <div v-if="subtitleTracks.length" class="subtitle-track-strip" role="group" aria-label="选择字幕语言">
            <button
              type="button"
              class="track-chip"
              :class="{ active: !subtitleEnabled || !subtitleActiveTrackId }"
              @click="emit('selectSubtitleTrack', null)"
            >
              关闭
            </button>
            <button
              v-for="track in subtitleTracks"
              :key="track.id"
              type="button"
              class="track-chip"
              :class="{ active: subtitleEnabled && subtitleActiveTrackId === track.id }"
              @click="emit('selectSubtitleTrack', track.id)"
            >
              <span>{{ track.lanDoc }}</span>
              <span v-if="track.isAi" class="track-ai">AI</span>
            </button>
          </div>

          <div v-if="subtitleStatus === 'loading' || subtitleCuesStatus === 'loading'" class="subtitle-skeleton">
            <UiSkeleton :lines="5" />
          </div>
          <div v-else-if="subtitleNeedLogin && !subtitleTracks.length" class="subtitle-empty">
            <p>该视频的官方或 AI 字幕需登录 B 站账号后获取</p>
            <button type="button" class="studio-pill-btn primary" @click="emit('login')">去登录</button>
          </div>
          <div v-else-if="subtitleStatus === 'error' || subtitleCuesStatus === 'error'" class="subtitle-empty">
            <p>{{ subtitleError || '字幕加载失败，请稍后重试' }}</p>
            <button type="button" class="studio-pill-btn" @click="emit('retrySubtitles')">重试</button>
          </div>
          <p v-else-if="!subtitleTracks.length" class="subtitle-empty-line">当前视频暂无字幕</p>
          <p v-else-if="!subtitleEnabled || !subtitleActiveTrackId" class="subtitle-empty-line">
            字幕已关闭，选择上方轨道即可开启
          </p>
          <div v-else class="subtitle-cue-list" role="list" aria-label="歌词与字幕列表">
            <div
              v-for="(cue, idx) in subtitleCues"
              :key="cue.index"
              class="subtitle-cue-row"
              :class="{ 'is-active': idx === activeCueIndex, 'is-looping': isCueLooping(cue) }"
              role="listitem"
            >
              <button
                type="button"
                class="cue-seek-btn"
                @click="emit('seek', cue.fromMs)"
              >
                <span class="cue-time">{{ formatTime(cue.fromMs) }}</span>
                <span class="cue-text">{{ cue.text }}</span>
              </button>
              <button
                type="button"
                class="cue-loop-btn"
                :aria-label="isCueLooping(cue) ? '取消循环此句' : '循环此句'"
                :aria-pressed="isCueLooping(cue)"
                @click.stop="emit('toggleCueLoop', cue)"
              >
                <Repeat aria-hidden="true" />
              </button>
            </div>
          </div>
        </slot>
      </div>

      <SleepTimerPanel
        v-else-if="resolvedTab === 'sleep'"
        :mode="sleepMode"
        :preset="sleepPreset"
        :formatted-remaining="sleepFormattedRemaining"
        :fading="sleepFading"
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
