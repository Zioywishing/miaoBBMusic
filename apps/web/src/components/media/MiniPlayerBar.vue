<script setup lang="ts">
import { computed, onBeforeUnmount, ref } from 'vue'
import { ListMusic, Music2, Pause, Play, SkipForward, X } from '@lucide/vue'
import { registerBackHandler } from '@/app/navigation/back'
import PlayerQueuePanel from '@/components/player/PlayerQueuePanel.vue'
import { UiDrawer, UiIconButton } from '@/components/ui'
import type { PlayerSession, VideoPartModel } from '@/types/app'
import type { PlayMode, QueueItem } from '@/types/queue'

const props = withDefaults(
  defineProps<{
    session: PlayerSession
    posterUrl?: string
    buffering?: boolean
    playbackError?: string
    loopActive?: boolean
    eqEnabled?: boolean
    parts?: VideoPartModel[]
    queueItems?: QueueItem[]
    currentQueueIndex?: number
    playMode?: PlayMode
    autoNext?: boolean
    canNext?: boolean
  }>(),
  {
    posterUrl: '',
    buffering: false,
    playbackError: '',
    loopActive: false,
    eqEnabled: false,
    parts: () => [],
    queueItems: () => [],
    currentQueueIndex: -1,
    playMode: 'order',
    autoNext: true,
    canNext: false,
  },
)

const emit = defineEmits<{
  open: []
  toggle: []
  next: []
  close: []
  selectPart: [partId: string]
  selectQueueItem: [index: number]
  removeQueueItem: [index: number]
  cyclePlayMode: []
  toggleAutoNext: [enabled: boolean]
  clearQueue: []
}>()

const queueOpen = ref(false)

const progressPercent = computed(() =>
  props.session.durationMs > 0
    ? Math.max(0, Math.min(100, (props.session.positionMs / props.session.durationMs) * 100))
    : 0,
)

const partBadge = computed(() => {
  if (props.parts.length <= 1) return ''
  const index = props.parts.findIndex((part) => part.partId === props.session.partId)
  return index >= 0 ? `P${index + 1}` : ''
})

const queueBadge = computed(() => {
  if (props.queueItems.length <= 1 || props.currentQueueIndex < 0) return ''
  return `${props.currentQueueIndex + 1}/${props.queueItems.length}`
})

const removeBack = registerBackHandler(() => {
  if (!queueOpen.value) return false
  queueOpen.value = false
  return true
})

onBeforeUnmount(removeBack)
</script>

<template>
  <aside class="mini-player-bar" role="region" aria-label="迷你播放器">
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
        aria-label="返回视频播放"
        @click="emit('open')"
      >
        <span class="mini-cover">
          <img v-if="posterUrl" :src="posterUrl" alt="" aria-hidden="true" />
          <Music2 v-else aria-hidden="true" />
        </span>
        <span class="mini-meta">
          <span class="mini-title">{{ session.title }}</span>
          <span class="mini-sub">
            <span class="mini-author">{{ session.authorName }}</span>
            <span v-if="partBadge" class="mini-badge">{{ partBadge }}</span>
            <span v-if="queueBadge" class="mini-badge">{{ queueBadge }}</span>
            <span v-if="eqEnabled" class="mini-badge">EQ</span>
            <span v-if="loopActive" class="mini-badge">A-B</span>
            <span v-if="playbackError" class="mini-error-dot" aria-label="播放异常" title="播放异常" />
          </span>
        </span>
      </button>

      <div class="mini-controls">
        <UiIconButton
          class="mini-btn"
          :aria-label="session.playing ? '暂停' : '播放'"
          @click="emit('toggle')"
        >
          <Pause v-if="session.playing" />
          <Play v-else />
        </UiIconButton>
        <UiIconButton
          class="mini-btn"
          aria-label="下一首"
          :disabled="!canNext"
          @click="emit('next')"
        >
          <SkipForward />
        </UiIconButton>
        <UiIconButton
          class="mini-btn"
          aria-label="播放队列"
          :aria-expanded="queueOpen"
          @click="queueOpen = !queueOpen"
        >
          <ListMusic />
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
      <UiDrawer v-if="queueOpen" title="播放队列" @close="queueOpen = false">
        <PlayerQueuePanel
          :parts="parts"
          :active-part-id="session.partId"
          :queue-items="queueItems"
          :current-queue-index="currentQueueIndex"
          :play-mode="playMode"
          :auto-next="autoNext"
          @select-part="emit('selectPart', $event)"
          @select-queue-item="emit('selectQueueItem', $event)"
          @remove-queue-item="emit('removeQueueItem', $event)"
          @cycle-play-mode="emit('cyclePlayMode')"
          @toggle-auto-next="emit('toggleAutoNext', $event)"
          @clear-queue="emit('clearQueue')"
        />
      </UiDrawer>
    </Transition>
  </aside>
</template>

<style scoped>
.mini-player-bar {
  position: fixed;
  z-index: 40;
  left: 50%;
  bottom: 0.75rem;
  transform: translateX(-50%);
  width: min(calc(100% - 5rem), 73rem);
  background: var(--surface);
  color: var(--ink);
  border: 1px solid var(--line);
  border-radius: var(--ui-radius, 0.25rem);
  overflow: hidden;
  box-shadow: 0 6px 24px #00000018;
}

.mini-progress-track {
  position: relative;
  width: 100%;
  height: 2px;
  background: var(--line);
}

.mini-progress-fill {
  height: 100%;
  background: var(--ink);
  transition: width 120ms linear;
}

.mini-progress-fill.is-buffering {
  animation: mini-pulse calc(var(--motion-duration, 0.15s) * 6) var(--motion-easing, ease) infinite alternate;
}

.mini-player-inner {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 0.75rem;
  height: 3.625rem;
  padding: 0 0.6rem;
}

.mini-main {
  flex: 1;
  min-width: 0;
  display: flex;
  align-items: center;
  gap: 0.75rem;
  min-height: 2.75rem;
  padding: 0.2rem 0.25rem;
  border: 0;
  border-radius: var(--ui-radius, 0.25rem);
  background: transparent;
  color: inherit;
  text-align: left;
  cursor: pointer;
}

.mini-main:hover {
  background: var(--soft);
}

.mini-cover {
  position: relative;
  display: grid;
  place-items: center;
  width: 4rem;
  height: 2.25rem;
  flex-shrink: 0;
  border-radius: var(--ui-radius, 0.25rem);
  background: var(--soft);
  color: var(--muted);
  overflow: hidden;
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
  gap: 0.1rem;
  min-width: 0;
  flex: 1;
}

.mini-title {
  font-size: 0.84rem;
  font-weight: 550;
  color: var(--ink);
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.mini-sub {
  display: flex;
  align-items: center;
  gap: 0.35rem;
  min-width: 0;
  font-size: 0.72rem;
  color: var(--muted);
}

.mini-author {
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
  min-width: 0;
}

.mini-badge {
  display: inline-flex;
  align-items: center;
  padding: 0 0.32rem;
  border: 1px solid var(--line);
  border-radius: var(--ui-radius, 0.25rem);
  background: var(--soft);
  color: var(--muted);
  font-size: 0.66rem;
  line-height: 1.45;
  font-variant-numeric: tabular-nums;
  flex-shrink: 0;
}

.mini-error-dot {
  width: 0.45rem;
  height: 0.45rem;
  border-radius: 50%;
  background: #b44137;
  flex-shrink: 0;
}

.mini-controls {
  display: flex;
  align-items: center;
  gap: 0.15rem;
  flex-shrink: 0;
}

.mini-btn {
  min-width: 2.5rem;
  min-height: 2.5rem;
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
    width: calc(100% - 2.5rem);
  }
}

@media (max-width: 600px) {
  .mini-player-bar {
    left: 0;
    right: 0;
    bottom: 0;
    transform: none;
    width: 100%;
    border-radius: 0;
    border-left: 0;
    border-right: 0;
    border-bottom: 0;
    padding-bottom: env(safe-area-inset-bottom, 0px);
  }

  .mini-player-inner {
    gap: 0.35rem;
    padding: 0 0.45rem;
  }

  .mini-cover {
    width: 3.4rem;
    height: 1.95rem;
  }

  .mini-btn {
    min-width: 2.5rem;
    width: 2.5rem;
    min-height: 2.5rem;
  }
}
</style>
