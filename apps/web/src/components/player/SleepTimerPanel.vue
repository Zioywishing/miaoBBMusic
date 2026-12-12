<script setup lang="ts">
import { Check } from '@lucide/vue'
import type { SleepTimerMode, SleepTimerPreset } from '@/stores/sleepTimer'

const PRESETS: ReadonlyArray<{ value: SleepTimerPreset; label: string }> = [
  { value: 0, label: '关闭' },
  { value: 15, label: '15 分钟' },
  { value: 30, label: '30 分钟' },
  { value: 45, label: '45 分钟' },
  { value: 60, label: '60 分钟' },
  { value: 'end-of-track', label: '播完当前视频停止' },
]

defineProps<{
  mode: SleepTimerMode
  preset: SleepTimerPreset
  formattedRemaining: string
  fading: boolean
}>()

const emit = defineEmits<{
  select: [preset: SleepTimerPreset]
}>()
</script>

<template>
  <section class="sleep-timer-panel" aria-label="定时关闭">
    <div v-if="mode !== 'off'" class="sleep-status-row" role="status">
      <span class="sleep-status-text">
        <template v-if="fading">音量渐弱中，即将暂停…</template>
        <template v-else-if="mode === 'end-of-track'">当前视频播完后自动停止</template>
        <template v-else>将在 {{ formattedRemaining }} 后渐弱暂停</template>
      </span>
      <button type="button" class="sleep-cancel-btn" @click="emit('select', 0)">
        {{ fading ? '取消定时' : '取消' }}
      </button>
    </div>

    <div class="sleep-option-list" role="radiogroup" aria-label="定时关闭预设">
      <button
        v-for="item in PRESETS"
        :key="String(item.value)"
        type="button"
        class="sleep-option"
        role="radio"
        :class="{ active: preset === item.value }"
        :aria-checked="preset === item.value"
        @click="emit('select', item.value)"
      >
        <span>{{ item.label }}</span>
        <Check v-if="preset === item.value" class="sleep-check" aria-hidden="true" />
      </button>
    </div>
  </section>
</template>

<style scoped>
.sleep-timer-panel {
  display: grid;
  gap: 0.25rem;
  color: var(--ink);
}

.sleep-status-row {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 0.75rem;
  padding: 0.35rem 0 0.75rem;
  border-bottom: 1px solid var(--line);
}

.sleep-status-text {
  font-size: 0.82rem;
  color: var(--ink);
  font-variant-numeric: tabular-nums;
}

.sleep-cancel-btn {
  min-height: 2.5rem;
  padding: 0.25rem 0.5rem;
  border: 0;
  border-radius: var(--ui-radius, 0.25rem);
  background: transparent;
  color: var(--muted);
  font: inherit;
  font-size: 0.78rem;
  cursor: pointer;
  flex-shrink: 0;
}

.sleep-cancel-btn:hover {
  background: var(--soft);
  color: var(--ink);
}

.sleep-option-list {
  display: grid;
}

.sleep-option {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 0.75rem;
  width: 100%;
  min-height: 3rem;
  padding: 0.5rem 0.25rem;
  border: 0;
  border-bottom: 1px solid var(--line);
  border-radius: 0;
  background: transparent;
  color: var(--muted);
  font: inherit;
  font-size: 0.85rem;
  text-align: left;
  cursor: pointer;
}

.sleep-option:hover {
  background: var(--soft);
  color: var(--ink);
}

.sleep-option.active {
  color: var(--ink);
  font-weight: 600;
}

.sleep-option:focus-visible,
.sleep-cancel-btn:focus-visible {
  outline: 2px solid var(--focus);
  outline-offset: 2px;
}

.sleep-check {
  width: 1rem;
  height: 1rem;
  flex-shrink: 0;
}
</style>
