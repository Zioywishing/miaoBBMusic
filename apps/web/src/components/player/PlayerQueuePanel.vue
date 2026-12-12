<script setup lang="ts">
import { computed } from 'vue'
import { Repeat, Repeat1, Shuffle, Trash2 } from '@lucide/vue'
import { UiButton, UiIconButton, UiSwitch } from '@/components/ui'
import type { VideoPartModel } from '@/types/app'
import type { PlayMode, QueueItem } from '@/types/queue'

const props = withDefaults(
  defineProps<{
    parts?: VideoPartModel[]
    activePartId?: string
    queueItems: QueueItem[]
    currentQueueIndex: number
    playMode: PlayMode
    autoNext: boolean
  }>(),
  { parts: () => [] },
)

const emit = defineEmits<{
  selectPart: [partId: string]
  selectQueueItem: [index: number]
  removeQueueItem: [index: number]
  cyclePlayMode: []
  toggleAutoNext: [enabled: boolean]
  clearQueue: []
}>()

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

function formatDuration(ms: number): string {
  const safe = Math.max(0, Math.floor(ms / 1000))
  const m = Math.floor(safe / 60)
  const s = safe % 60
  return `${m}:${String(s).padStart(2, '0')}`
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

    <div v-if="parts.length > 1" class="section-block">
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

    <div class="section-block">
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
  gap: 1rem;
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

.section-block {
  display: grid;
  gap: 0.45rem;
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
</style>
