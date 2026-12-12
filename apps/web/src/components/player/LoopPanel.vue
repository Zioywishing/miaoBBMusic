<script setup lang="ts">
import { computed } from 'vue'
import { UiButton } from '@/components/ui'

const props = defineProps<{
  loopA: number | null
  loopB: number | null
  loopCount: number
  positionMs: number
  durationMs: number
  rate: number
}>()

const emit = defineEmits<{
  setA: []
  setB: []
  clear: []
  nudgeA: [deltaMs: number]
  nudgeB: [deltaMs: number]
  rate: [value: number]
}>()

const PRACTICE_RATES = [0.5, 0.75, 1] as const

const activeLoop = computed(() => props.loopA !== null && props.loopB !== null)

function formatTimestamp(ms: number | null): string {
  if (ms === null || !Number.isFinite(ms)) return '--:--.-'
  const clamped = Math.max(0, ms)
  const minutes = Math.floor(clamped / 60_000)
  const seconds = Math.floor((clamped % 60_000) / 1000)
  const tenths = Math.floor((clamped % 1000) / 100)
  return `${String(minutes).padStart(2, '0')}:${String(seconds).padStart(2, '0')}.${tenths}`
}
</script>

<template>
  <section class="loop-panel" aria-label="区间循环">
    <header class="panel-header">
      <h3 class="panel-title">A-B 区间循环</h3>
      <span v-if="activeLoop || loopCount > 0" class="loop-badge">已循环 {{ loopCount }} 次</span>
    </header>

    <div class="point-list">
      <div class="point-row">
        <div class="point-info">
          <span class="point-label">A 点</span>
          <span class="point-time">{{ formatTimestamp(loopA) }}</span>
        </div>
        <div class="nudge-group">
          <UiButton
            class="nudge-btn"
            aria-label="A 点提前 0.5 秒"
            :disabled="loopA === null || loopA <= 0"
            @click="emit('nudgeA', -500)"
          >
            -0.5s
          </UiButton>
          <UiButton
            class="nudge-btn"
            aria-label="A 点延后 0.5 秒"
            :disabled="loopA === null || (loopB !== null && loopA + 500 > loopB - 500)"
            @click="emit('nudgeA', 500)"
          >
            +0.5s
          </UiButton>
        </div>
      </div>

      <div class="point-row">
        <div class="point-info">
          <span class="point-label">B 点</span>
          <span class="point-time">{{ formatTimestamp(loopB) }}</span>
        </div>
        <div class="nudge-group">
          <UiButton
            class="nudge-btn"
            aria-label="B 点提前 0.5 秒"
            :disabled="loopB === null || (loopA !== null && loopB - 500 < loopA + 500)"
            @click="emit('nudgeB', -500)"
          >
            -0.5s
          </UiButton>
          <UiButton
            class="nudge-btn"
            aria-label="B 点延后 0.5 秒"
            :disabled="loopB === null || (durationMs > 0 && loopB >= durationMs)"
            @click="emit('nudgeB', 500)"
          >
            +0.5s
          </UiButton>
        </div>
      </div>
    </div>

    <div class="action-grid">
      <UiButton @click="emit('setA')">设 A 点 (A)</UiButton>
      <UiButton @click="emit('setB')">设 B 点 (B)</UiButton>
      <UiButton
        class="clear-btn"
        :disabled="loopA === null && loopB === null"
        @click="emit('clear')"
      >
        清除循环 (X)
      </UiButton>
    </div>

    <div class="speed-section">
      <span class="section-label">练唱倍速</span>
      <div class="speed-grid" role="group" aria-label="快捷倍速">
        <button
          v-for="speed in PRACTICE_RATES"
          :key="speed"
          type="button"
          class="speed-chip"
          :class="{ active: Math.abs(rate - speed) < 0.01 }"
          :aria-pressed="Math.abs(rate - speed) < 0.01"
          @click="emit('rate', speed)"
        >
          {{ speed.toFixed(speed === 1 ? 1 : speed === 0.5 ? 1 : 2) }}×
        </button>
      </div>
    </div>
  </section>
</template>

<style scoped>
.loop-panel {
  display: grid;
  gap: 1rem;
  color: var(--ink);
}

.panel-header {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 0.5rem;
  padding-bottom: 0.75rem;
  border-bottom: 1px solid var(--line);
}

.panel-title {
  margin: 0;
  font-size: 0.9rem;
  font-weight: 600;
}

.loop-badge {
  display: inline-flex;
  align-items: center;
  padding: 0.1rem 0.45rem;
  border: 1px solid var(--line);
  border-radius: var(--ui-radius, 0.25rem);
  background: var(--soft);
  color: var(--ink);
  font-size: 0.72rem;
  font-variant-numeric: tabular-nums;
}

.point-list {
  display: grid;
  gap: 0.5rem;
}

.point-row {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 0.5rem;
  padding: 0.5rem 0;
  border-bottom: 1px solid var(--line);
}

.point-info {
  display: grid;
  gap: 0.15rem;
}

.point-label {
  color: var(--muted);
  font-size: 0.74rem;
}

.point-time {
  font-size: 0.9rem;
  font-variant-numeric: tabular-nums;
}

.nudge-group {
  display: flex;
  gap: 0.35rem;
}

.nudge-btn {
  min-height: 2.5rem;
  padding: 0.3rem 0.55rem;
  font-size: 0.74rem;
  font-variant-numeric: tabular-nums;
}

.action-grid {
  display: grid;
  grid-template-columns: repeat(2, minmax(0, 1fr));
  gap: 0.5rem;
}

.clear-btn {
  grid-column: 1 / -1;
}

.speed-section {
  display: grid;
  gap: 0.5rem;
  padding-top: 0.5rem;
  border-top: 1px solid var(--line);
}

.section-label {
  color: var(--muted);
  font-size: 0.78rem;
}

.speed-grid {
  display: grid;
  grid-template-columns: repeat(3, minmax(0, 1fr));
  gap: 0.4rem;
}

.speed-chip {
  display: inline-flex;
  align-items: center;
  justify-content: center;
  min-height: 2.5rem;
  padding: 0.35rem 0.5rem;
  border: 1px solid var(--line);
  border-radius: var(--ui-radius, 0.25rem);
  background: var(--surface);
  color: var(--muted);
  font: inherit;
  font-size: 0.8rem;
  font-variant-numeric: tabular-nums;
  cursor: pointer;
}

.speed-chip:hover {
  background: var(--soft);
  color: var(--ink);
}

.speed-chip.active {
  background: var(--ink);
  border-color: var(--ink);
  color: var(--surface);
}

.speed-chip:focus-visible {
  outline: 2px solid var(--focus);
  outline-offset: 2px;
}
</style>
