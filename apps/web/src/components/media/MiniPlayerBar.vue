<script setup lang="ts">
import { computed, onBeforeUnmount, ref, watch } from 'vue'
import { Clock, ListVideo, Pause, Play, SkipForward, X } from '@lucide/vue'
import { registerBackHandler } from '@/app/navigation/back'
import PlayerQueuePanel from '@/components/player/PlayerQueuePanel.vue'
import SleepTimerPanel from '@/components/player/SleepTimerPanel.vue'
import { EditorialTabs, UiDrawer, UiIconButton } from '@/components/ui'
import type { SleepTimerMode, SleepTimerPreset } from '@/stores/sleepTimer'
import type { PlayerSession, VideoPartModel } from '@/types/app'
import type { PlayMode, QueueItem } from '@/types/queue'

const DRAWER_TABS = [
  { value: 'queue', label: '播放队列' },
  { value: 'sleep', label: '定时关闭' },
]

const props = withDefaults(
  defineProps<{
    session: PlayerSession
    posterUrl?: string
    buffering?: boolean
    playbackError?: string
    loopActive?: boolean
    parts?: VideoPartModel[]
    queueItems?: QueueItem[]
    currentQueueIndex?: number
    playMode?: PlayMode
    autoNext?: boolean
    canPrev?: boolean
    canNext?: boolean
    sleepTimerMode?: SleepTimerMode
    sleepTimerPreset?: SleepTimerPreset
    sleepTimerFormatted?: string
    sleepTimerFading?: boolean
    dormant?: boolean
  }>(),
  {
    posterUrl: '',
    buffering: false,
    playbackError: '',
    loopActive: false,
    parts: () => [],
    queueItems: () => [],
    currentQueueIndex: -1,
    playMode: 'order',
    autoNext: true,
    canPrev: false,
    canNext: false,
    sleepTimerMode: 'off',
    sleepTimerPreset: 0,
    sleepTimerFormatted: '',
    sleepTimerFading: false,
    dormant: false,
  },
)

const emit = defineEmits<{
  open: []
  toggle: []
  prev: []
  next: []
  close: []
  selectPart: [partId: string]
  selectQueueItem: [index: number]
  removeQueueItem: [index: number]
  moveQueueItem: [fromIndex: number, toIndex: number]
  cyclePlayMode: []
  toggleAutoNext: [enabled: boolean]
  clearQueue: []
  selectSleepTimer: [preset: SleepTimerPreset]
}>()

const drawerOpen = ref(false)
const drawerTab = ref<'queue' | 'sleep'>('queue')

const progressPercent = computed(() =>
  props.session.durationMs > 0
    ? Math.max(0, Math.min(100, (props.session.positionMs / props.session.durationMs) * 100))
    : 0,
)

const sleepActive = computed(() => props.sleepTimerMode !== 'off')
const sleepInlineText = computed(() => {
  if (!sleepActive.value) return ''
  if (props.sleepTimerFading) return '即将暂停'
  return props.sleepTimerFormatted || ''
})

watch(
  () => props.dormant,
  (isDormant) => {
    if (isDormant) {
      drawerTab.value = 'queue'
    }
  },
)

function openDrawer(tab: 'queue' | 'sleep') {
  const effectiveTab = props.dormant ? 'queue' : tab
  if (drawerOpen.value && drawerTab.value === effectiveTab) {
    drawerOpen.value = false
    return
  }
  drawerTab.value = effectiveTab
  drawerOpen.value = true
}

function onDrawerTabChange(value: string | number) {
  drawerTab.value = !props.dormant && value === 'sleep' ? 'sleep' : 'queue'
}

function handleSelectQueueItem(index: number) {
  if (props.dormant) {
    drawerOpen.value = false
  }
  emit('selectQueueItem', index)
}

function triggerDrawerNext() {
  if (!props.canNext) return
  emit('next')
}

const EDGE_GUARD_PX = 28
const SWIPE_LOCK_PX = 10
const SWIPE_TRIGGER_PX = 48
const SWIPE_RATIO = 1.5

const swipeOffsetX = ref(0)
let pointerId: number | null = null
let startX = 0
let startY = 0
let axis: 'none' | 'x' | 'y' = 'none'
let suppressNextClick = false

function prefersReducedMotion(): boolean {
  return typeof window !== 'undefined'
    && typeof window.matchMedia === 'function'
    && window.matchMedia('(prefers-reduced-motion: reduce)').matches
}

const metaSwipeStyle = computed((): Record<string, string> => {
  if (!swipeOffsetX.value) return {}
  return { transform: `translateX(${swipeOffsetX.value}px)` }
})

function resetSwipe() {
  pointerId = null
  axis = 'none'
  swipeOffsetX.value = 0
}

function onMainPointerDown(event: PointerEvent) {
  if (props.dormant) return
  if (event.pointerType === 'mouse' && event.button !== 0) return
  const viewportW = typeof window !== 'undefined' ? window.innerWidth : 0
  if (viewportW > 0 && (event.clientX < EDGE_GUARD_PX || event.clientX > viewportW - EDGE_GUARD_PX)) {
    return
  }
  pointerId = event.pointerId
  startX = event.clientX
  startY = event.clientY
  axis = 'none'
  suppressNextClick = false
  swipeOffsetX.value = 0
}

function onMainPointerMove(event: PointerEvent) {
  if (pointerId === null || event.pointerId !== pointerId) return
  const dx = event.clientX - startX
  const dy = event.clientY - startY

  if (axis === 'none') {
    if (Math.hypot(dx, dy) < SWIPE_LOCK_PX) return
    if (Math.abs(dx) > Math.abs(dy) * SWIPE_RATIO) {
      axis = 'x'
      suppressNextClick = true
    } else {
      axis = 'y'
      return
    }
  }

  if (axis !== 'x') return
  swipeOffsetX.value = prefersReducedMotion() ? 0 : Math.max(-36, Math.min(36, Math.round(dx * 0.4)))
}

function onMainPointerUp(event: PointerEvent) {
  if (pointerId === null || event.pointerId !== pointerId) return
  const dx = event.clientX - startX
  const dy = event.clientY - startY
  const wasHorizontal = axis === 'x'
  resetSwipe()

  if (!wasHorizontal) return
  if (Math.abs(dx) >= SWIPE_TRIGGER_PX && Math.abs(dx) > Math.abs(dy) * SWIPE_RATIO) {
    if (dx <= -SWIPE_TRIGGER_PX && props.canNext) emit('next')
    else if (dx >= SWIPE_TRIGGER_PX && props.canPrev) emit('prev')
  }
}

function onMainPointerCancel(event: PointerEvent) {
  if (pointerId === null || event.pointerId !== pointerId) return
  suppressNextClick = false
  resetSwipe()
}

function onMainClick() {
  if (suppressNextClick) {
    suppressNextClick = false
    return
  }
  emit('open')
}

const removeBack = registerBackHandler(() => {
  if (!drawerOpen.value) return false
  drawerOpen.value = false
  return true
})

onBeforeUnmount(removeBack)
</script>

<template>
  <aside
    class="mini-player-bar"
    :class="{ 'is-dormant': dormant }"
    :data-dormant="dormant ? 'true' : undefined"
    role="region"
    aria-label="迷你播放器"
  >
    <div class="mini-progress-track" aria-hidden="true">
      <div
        class="mini-progress-fill"
        :class="{ 'is-buffering': buffering }"
        :style="{ width: `${progressPercent}%` }"
      />
    </div>

    <div class="mini-player-inner">
      <button
        type="button"
        class="mini-main"
        :aria-label="dormant ? '打开已恢复的队列视频' : '返回视频播放'"
        @pointerdown="onMainPointerDown"
        @pointermove="onMainPointerMove"
        @pointerup="onMainPointerUp"
        @pointercancel="onMainPointerCancel"
        @click="onMainClick"
      >
        <span class="mini-cover">
          <img v-if="posterUrl" :src="posterUrl" loading="lazy" decoding="async" alt="" aria-hidden="true" />
          <Play v-else aria-hidden="true" />
        </span>
        <span class="mini-meta" :style="metaSwipeStyle">
          <span class="mini-title">{{ session.title }}</span>
          <span class="mini-sub">
            <span class="mini-author">{{ session.authorName }}</span>
            <span v-if="dormant" class="mini-dormant-meta">· 上次队列</span>
            <span v-if="!dormant && sleepInlineText" class="mini-sleep-meta" aria-label="定时关闭状态">
              · {{ sleepInlineText }}
            </span>
            <span v-if="!dormant && playbackError" class="mini-error-dot" aria-label="播放异常" title="播放异常" />
          </span>
        </span>
      </button>

      <div class="mini-controls">
        <UiIconButton
          class="mini-btn mini-play-btn"
          :aria-label="session.playing ? '暂停' : '播放'"
          @click="emit('toggle')"
        >
          <Pause v-if="session.playing" />
          <Play v-else />
        </UiIconButton>
        <UiIconButton
          class="mini-btn mini-next-btn"
          aria-label="下一个"
          :disabled="!canNext"
          @click="emit('next')"
        >
          <SkipForward />
        </UiIconButton>
        <UiIconButton
          v-if="!dormant"
          class="mini-btn mini-sleep-btn"
          :class="{ 'is-active': sleepActive }"
          :aria-label="sleepInlineText ? `定时关闭 (${sleepInlineText})` : '定时关闭'"
          :aria-expanded="drawerOpen && drawerTab === 'sleep'"
          @click="openDrawer('sleep')"
        >
          <Clock />
        </UiIconButton>
        <UiIconButton
          class="mini-btn"
          aria-label="播放队列"
          :aria-expanded="drawerOpen && drawerTab === 'queue'"
          @click="openDrawer('queue')"
        >
          <ListVideo />
        </UiIconButton>
        <UiIconButton
          class="mini-btn"
          aria-label="关闭迷你播放器"
          @click="emit('close')"
        >
          <X />
        </UiIconButton>
      </div>
    </div>

    <Transition name="dialog-motion">
      <UiDrawer
        v-if="drawerOpen"
        :title="drawerTab === 'sleep' ? '定时关闭' : '播放队列'"
        @close="drawerOpen = false"
      >
        <div class="mini-drawer-content">
          <EditorialTabs
            v-if="!dormant"
            stretch
            compact
            aria-label="迷你播放器面板"
            :model-value="drawerTab"
            :items="DRAWER_TABS"
            @change="onDrawerTabChange"
          />

          <div v-if="dormant || drawerTab === 'queue'" class="mini-drawer-body">
            <button
              v-if="canNext"
              type="button"
              class="drawer-next-btn"
              @click="triggerDrawerNext"
            >
              <SkipForward aria-hidden="true" />
              <span>播放下一个</span>
            </button>
            <PlayerQueuePanel
              :parts="parts"
              :active-part-id="session.partId"
              :queue-items="queueItems"
              :current-queue-index="currentQueueIndex"
              :play-mode="playMode"
              :auto-next="autoNext"
              :active-video-id="session.videoId"
              @select-part="emit('selectPart', $event)"
              @select-queue-item="handleSelectQueueItem"
              @remove-queue-item="emit('removeQueueItem', $event)"
              @move-queue-item="(from, to) => emit('moveQueueItem', from, to)"
              @cycle-play-mode="emit('cyclePlayMode')"
              @toggle-auto-next="emit('toggleAutoNext', $event)"
              @clear-queue="emit('clearQueue')"
            />
          </div>

          <div v-else class="mini-drawer-body">
            <SleepTimerPanel
              :mode="sleepTimerMode"
              :preset="sleepTimerPreset"
              :formatted-remaining="sleepTimerFormatted"
              :fading="sleepTimerFading"
              :queue-length="queueItems.length"
              @select="emit('selectSleepTimer', $event)"
            />
          </div>
        </div>
      </UiDrawer>
    </Transition>
  </aside>
</template>

<style scoped>
.mini-player-bar {
  position: fixed;
  z-index: 36;
  left: 1rem;
  right: 1rem;
  bottom: calc(var(--bottom-nav-offset, 0px) + 0.75rem);
  width: min(74rem, calc(100% - 2rem));
  margin: 0 auto;
  background: var(--surface-3);
  color: var(--ink);
  border: 1px solid var(--border-strong);
  border-radius: var(--radius-lg, 16px);
  box-shadow: var(--shadow-md);
  overflow: hidden;
}

.mini-progress-track {
  position: absolute;
  top: 0;
  left: 0;
  right: 0;
  height: 2px;
  background: var(--border-subtle);
  pointer-events: none;
}

.mini-progress-fill {
  height: 100%;
  background: var(--cta-bg);
  transition: width 120ms linear;
}

.mini-progress-fill.is-buffering {
  animation: mini-pulse calc(var(--motion-duration, 0.16s) * 6) var(--motion-easing, ease) infinite alternate;
}

.mini-player-inner {
  height: 3.5rem;
  padding: 0 0.75rem 0 0.625rem;
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 0.875rem;
}

.mini-main {
  flex: 1;
  min-width: 0;
  display: flex;
  align-items: center;
  gap: 0.75rem;
  min-height: 2.75rem;
  padding: 0.25rem 0.4rem 0.25rem 0.25rem;
  border: 0;
  border-radius: var(--radius-sm, 10px);
  background: transparent;
  color: inherit;
  text-align: left;
  cursor: pointer;
  touch-action: pan-y;
  transition: background var(--motion-duration) var(--motion-easing), opacity var(--motion-duration) var(--motion-easing);
}

.mini-main:hover {
  background: var(--surface-2);
}

.mini-main:active:not(:disabled) {
  background: var(--surface-hover);
  opacity: 0.82;
}

.mini-cover {
  position: relative;
  display: grid;
  place-items: center;
  width: 3.75rem;
  height: 2.25rem;
  flex-shrink: 0;
  border-radius: var(--radius-sm, 10px);
  background: var(--surface-2);
  color: var(--muted);
  overflow: hidden;
}

.mini-cover::after {
  content: '';
  position: absolute;
  inset: 0;
  border-radius: inherit;
  box-shadow: inset 0 0 0 1px var(--border-inner);
  pointer-events: none;
}

.mini-cover img {
  display: block;
  width: 100%;
  height: 100%;
  object-fit: cover;
}

.mini-cover svg {
  width: 1rem;
  height: 1rem;
}

.mini-meta {
  display: grid;
  gap: 0.125rem;
  min-width: 0;
  flex: 1;
}

.mini-title {
  font-size: var(--text-body, 0.875rem);
  font-weight: 550;
  line-height: 1.35;
  color: var(--ink);
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.mini-sub {
  display: flex;
  align-items: center;
  gap: 0.25rem;
  min-width: 0;
  overflow: hidden;
  font-size: var(--text-micro, 0.75rem);
  color: var(--muted);
}

.mini-author {
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
  min-width: 0;
}

.mini-dormant-meta {
  flex-shrink: 0;
  white-space: nowrap;
  color: var(--muted);
}

.mini-sleep-meta {
  flex-shrink: 0;
  white-space: nowrap;
  font-variant-numeric: tabular-nums;
  color: var(--ink-secondary);
}

.mini-error-dot {
  width: 0.4rem;
  height: 0.4rem;
  border-radius: 50%;
  background: var(--danger);
  flex-shrink: 0;
}

.mini-controls {
  display: flex;
  align-items: center;
  gap: 0.25rem;
  flex-shrink: 0;
}

.mini-btn {
  width: 2.25rem;
  min-width: 2.25rem;
  min-height: 2.25rem;
  border-radius: var(--radius-pill, 999px);
  color: var(--ink);
}

.mini-play-btn {
  background: var(--surface-2);
  border-color: var(--border-subtle);
}

.mini-play-btn:hover:not(:disabled) {
  background: var(--surface-hover);
  border-color: var(--border-strong);
}

.mini-btn:active:not(:disabled) {
  background: var(--surface-hover);
  opacity: 0.78;
}

.mini-sleep-btn {
  color: var(--muted);
}

.mini-sleep-btn.is-active {
  color: var(--ink);
  background: var(--surface-2);
}

.mini-drawer-content {
  display: grid;
  gap: 1rem;
}

.mini-drawer-body {
  display: grid;
  gap: 0.75rem;
}

.drawer-next-btn {
  display: none;
  align-items: center;
  justify-content: flex-start;
  gap: 0.5rem;
  width: 100%;
  min-height: 2.75rem;
  padding: 0.5rem 0.85rem;
  border: 1px solid var(--border-subtle);
  border-radius: var(--radius-sm, 10px);
  background: var(--surface-2);
  color: var(--ink);
  font: inherit;
  font-size: var(--text-body, 0.875rem);
  font-weight: 500;
  cursor: pointer;
  transition: background var(--motion-duration) var(--motion-easing), opacity var(--motion-duration) var(--motion-easing);
}

.drawer-next-btn:hover {
  background: var(--surface-hover);
}

.drawer-next-btn:active:not(:disabled) {
  opacity: 0.78;
}

@keyframes mini-pulse {
  from { opacity: 0.45; }
  to { opacity: 1; }
}

@media (prefers-reduced-motion: reduce) {
  .mini-progress-fill.is-buffering { animation: none; }
}

@media (max-width: 750px) {
  .mini-player-bar {
    left: 0;
    right: 0;
    bottom: var(--bottom-nav-offset, 0px);
    width: 100%;
    margin: 0;
    border: 0;
    border-top: 1px solid var(--border-strong);
    border-radius: 0;
    padding-bottom: var(--mini-player-safe-bottom, env(safe-area-inset-bottom, 0px));
  }

  .mini-player-inner {
    padding: 0 0.75rem;
    gap: 0.5rem;
  }
}

@media (max-width: 750px), (pointer: coarse) {
  .mini-btn {
    width: 2.75rem;
    min-width: 2.75rem;
    min-height: 2.75rem;
  }
}

@media (max-width: 519px) {
  .mini-sleep-btn {
    display: none;
  }
}

@media (max-width: 420px) {
  .mini-player-inner {
    padding: 0 0.5rem;
    gap: 0.35rem;
  }

  .mini-main {
    gap: 0.5rem;
    padding: 0.2rem 0.15rem;
  }

  .mini-cover {
    width: 3rem;
    height: 1.875rem;
    border-radius: 8px;
  }

  .mini-controls {
    gap: 0.125rem;
  }

  .mini-next-btn {
    display: none;
  }

  .drawer-next-btn {
    display: flex;
  }
}

@media (max-width: 340px) {
  .mini-player-inner {
    padding: 0 0.4rem;
    gap: 0.25rem;
  }

  .mini-cover {
    width: 2.75rem;
    height: 1.75rem;
  }
}
</style>
