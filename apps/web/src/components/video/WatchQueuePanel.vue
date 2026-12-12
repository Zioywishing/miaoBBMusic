<script setup lang="ts">
import { computed, ref, watch } from 'vue'
import { ListOrdered, Repeat, Repeat1, Shuffle, X } from '@lucide/vue'
import { UiButton, UiEmptyState, UiIconButton, UiSegmented, type UiOption } from '@/components/ui'
import { useServices } from '@/services/context'
import { useQueueStore } from '@/stores/queue'
import { useSettingsStore } from '@/stores/settings'
import type { PlayMode, QueueItem } from '@/types/queue'

export interface WatchPartItem {
  partId: string
  label: string
  durationLabel: string
}

const props = withDefaults(
  defineProps<{
    videoId: string
    parts: WatchPartItem[]
    activePartId?: string
    playPending?: string
    alwaysShow?: boolean
  }>(),
  {
    activePartId: '',
    playPending: '',
    alwaysShow: false,
  },
)

const emit = defineEmits<{
  playPart: [partId: string]
  openQueueItem: [item: QueueItem, index: number]
}>()

const services = useServices()
const queueStore = useQueueStore()
const settingsStore = useSettingsStore()

const hasMultipart = computed(() => props.parts.length > 1)
const hasQueue = computed(() => queueStore.items.length > 0)
const showPanel = computed(() => props.alwaysShow || hasMultipart.value || hasQueue.value)
const showToggle = computed(() => hasMultipart.value && hasQueue.value)

const activeTab = ref<'parts' | 'queue'>(hasMultipart.value ? 'parts' : 'queue')
const modePending = ref(false)
const modeError = ref('')

watch(
  [hasMultipart, hasQueue],
  ([multi, queued]) => {
    if (multi && !queued) {
      activeTab.value = 'parts'
    } else if (!multi && queued) {
      activeTab.value = 'queue'
    }
  },
  { immediate: true },
)

const tabOptions = computed<UiOption[]>(() => [
  { value: 'parts', label: `分P (${props.parts.length})` },
  { value: 'queue', label: `播放队列 (${queueStore.items.length})` },
])

const effectiveTab = computed<'parts' | 'queue'>(() => {
  if (showToggle.value) return activeTab.value
  if (hasMultipart.value) return 'parts'
  if (hasQueue.value) return 'queue'
  return props.parts.length > 0 ? 'parts' : 'queue'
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

function handleTabChange(value: string | number) {
  activeTab.value = value === 'queue' ? 'queue' : 'parts'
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
</script>

<template>
  <section v-if="showPanel" class="queue-panel" aria-label="分P与播放队列">
    <header class="panel-header">
      <UiSegmented
        v-if="showToggle"
        aria-label="切换分P与播放队列"
        :model-value="activeTab"
        :items="tabOptions"
        @change="handleTabChange"
      />
      <template v-else-if="effectiveTab === 'parts'">
        <h2>分 P 列表</h2>
        <span class="panel-count">共 {{ parts.length }} P</span>
      </template>
      <template v-else>
        <h2>播放队列</h2>
        <span class="panel-count">{{ displayQueuePosition }}</span>
      </template>
    </header>

    <div v-if="effectiveTab === 'parts'" class="parts-list" aria-label="分 P 列表">
      <UiButton
        v-for="(part, index) in parts"
        :key="part.partId"
        class="part-row"
        :class="{ active: part.partId === activePartId }"
        :aria-label="`播放分P ${part.label}`"
        :aria-current="part.partId === activePartId ? 'true' : undefined"
        :loading="playPending === part.partId"
        @click="emit('playPart', part.partId)"
      >
        <span class="row-index">P{{ index + 1 }}</span>
        <span class="row-title">{{ part.label }}</span>
        <span class="row-time">{{ part.durationLabel }}</span>
      </UiButton>
    </div>

    <div v-else class="queue-content">
      <div v-if="hasQueue" class="queue-toolbar">
        <span class="queue-progress">{{ displayQueuePosition }}</span>
        <div class="queue-controls">
          <UiButton
            class="mode-btn"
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
            class="text-button clear-btn"
            aria-label="清空播放队列"
            @click="queueStore.clear()"
          >
            清空
          </UiButton>
        </div>
      </div>

      <p v-if="modeError" class="mode-error" role="alert">{{ modeError }}</p>

      <ul v-if="hasQueue" class="queue-list">
        <li
          v-for="(item, index) in queueStore.items"
          :key="`${item.videoId}-${item.partId}-${index}`"
          class="queue-row"
          :class="{ active: isQueueItemActive(item, index) }"
        >
          <button
            type="button"
            class="queue-select"
            :aria-current="isQueueItemActive(item, index) ? 'true' : undefined"
            @click="emit('openQueueItem', item, index)"
          >
            <span class="row-index">{{ index + 1 }}</span>
            <span class="queue-text">
              <strong class="row-title">{{ item.title }}</strong>
              <small class="row-sub">{{ item.authorName }}</small>
            </span>
            <span v-if="item.durationMs > 0" class="row-time">{{ formatDuration(item.durationMs) }}</span>
          </button>
          <UiIconButton
            class="remove-btn"
            :aria-label="`从队列移除 ${item.title}`"
            @click="queueStore.removeAt(index)"
          >
            <X />
          </UiIconButton>
        </li>
      </ul>

      <UiEmptyState v-else>
        播放队列为空，可在收藏夹点击“播放全部”添加
      </UiEmptyState>
    </div>
  </section>
</template>

<style scoped>
.queue-panel {
  display: grid;
  gap: .75rem;
  padding: .9rem;
  border: 1px solid var(--line);
  border-radius: var(--ui-radius, .25rem);
  background: var(--surface);
}

.panel-header {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: .5rem;
}

.panel-header h2 {
  font-size: .92rem;
  font-weight: 600;
}

.panel-count {
  font-size: .76rem;
  color: var(--muted);
  font-variant-numeric: tabular-nums;
}

.parts-list {
  display: grid;
  max-height: 20rem;
  overflow: auto;
}

.part-row {
  width: 100%;
  min-height: 2.75rem;
  display: grid;
  grid-template-columns: 2.1rem minmax(0, 1fr) auto;
  align-items: center;
  text-align: left;
  justify-content: start;
  gap: .5rem;
  padding: .45rem .55rem;
  border: 0;
  border-bottom: 1px solid var(--line);
  border-radius: 0;
  font-size: .82rem;
}

.part-row:last-child {
  border-bottom: 0;
}

.part-row.active {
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
  gap: .6rem;
}

.queue-toolbar {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: .5rem;
  padding-bottom: .5rem;
  border-bottom: 1px solid var(--line);
}

.queue-progress {
  font-size: .76rem;
  color: var(--muted);
  font-variant-numeric: tabular-nums;
}

.queue-controls {
  display: inline-flex;
  align-items: center;
  gap: .4rem;
}

.mode-btn {
  min-height: 2rem;
  padding: .25rem .6rem;
  font-size: .76rem;
}

.mode-btn svg {
  width: .9rem;
  height: .9rem;
}

.clear-btn {
  min-height: 2rem;
  padding: .25rem .4rem;
  font-size: .76rem;
}

.mode-error {
  font-size: .76rem;
  color: #b44137;
}

.queue-list {
  display: grid;
  margin: 0;
  padding: 0;
  list-style: none;
  max-height: 20rem;
  overflow: auto;
}

.queue-row {
  display: grid;
  grid-template-columns: minmax(0, 1fr) auto;
  align-items: center;
  border-bottom: 1px solid var(--line);
}

.queue-row:last-child {
  border-bottom: 0;
}

.queue-row.active {
  background: var(--soft);
}

.queue-select {
  display: grid;
  grid-template-columns: 1.5rem minmax(0, 1fr) auto;
  align-items: center;
  gap: .5rem;
  width: 100%;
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
  width: 2rem;
  min-height: 2rem;
  padding: .3rem;
  color: var(--muted);
}

.remove-btn svg {
  width: .9rem;
  height: .9rem;
}
</style>
