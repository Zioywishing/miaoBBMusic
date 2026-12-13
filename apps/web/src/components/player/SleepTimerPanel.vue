<script setup lang="ts">
import { computed } from 'vue'
import { Check } from '@lucide/vue'
import type { SleepTimerMode, SleepTimerPreset } from '@/stores/sleepTimer'

const BASE_PRESETS: ReadonlyArray<{ value: SleepTimerPreset; label: string }> = [
  { value: 0, label: '关闭' },
  { value: 15, label: '15 分钟' },
  { value: 30, label: '30 分钟' },
  { value: 45, label: '45 分钟' },
  { value: 60, label: '60 分钟' },
  { value: 'end-of-track', label: '播完当前视频停止' },
]

const props = withDefaults(
  defineProps<{
    mode: SleepTimerMode
    preset: SleepTimerPreset
    formattedRemaining: string
    fading: boolean
    queueLength?: number
  }>(),
  {
    queueLength: 0,
  },
)

const emit = defineEmits<{
  select: [preset: SleepTimerPreset]
}>()

const visiblePresets = computed(() => {
  if (props.queueLength > 1 || props.preset === 'end-of-queue') {
    return [
      ...BASE_PRESETS,
      { value: 'end-of-queue' as const, label: '播完当前队列停止' },
    ]
  }
  return BASE_PRESETS
})
</script>

<template>
  <section class="sleep-timer-panel" aria-label="定时关闭">
    <div v-if="mode !== 'off'" class="sleep-status-row" role="status">
      <span class="sleep-status-text">
        <template v-if="fading">音量渐弱中，即将暂停…</template>
        <template v-else-if="mode === 'end-of-track'">当前视频播完后自动停止</template>
        <template v-else-if="mode === 'end-of-queue'">当前队列播完后自动停止</template>
        <template v-else>将在 {{ formattedRemaining }} 后渐弱暂停</template>
      </span>
      <button type="button" class="sleep-cancel-btn" @click="emit('select', 0)">
        {{ fading ? '取消定时' : '取消' }}
      </button>
    </div>

    <div class="sleep-option-list" role="radiogroup" aria-label="定时关闭预设">
      <button
        v-for="item in visiblePresets"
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
  gap: 0.75rem;
  color: var(--ink);
}

.sleep-status-row {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 0.75rem;
  padding: 0.55rem 0.75rem 0.55rem 0.875rem;
  border: 1px solid var(--border-strong);
  border-radius: var(--radius-md, 12px);
  background: var(--surface-2);
}

.sleep-status-text {
  font-size: var(--text-meta, 0.8125rem);
  font-weight: 500;
  color: var(--ink);
  font-variant-numeric: tabular-nums;
}

.sleep-cancel-btn {
  min-height: 2rem;
  padding: 0.2rem 0.75rem;
  border: 1px solid var(--border-subtle);
  border-radius: var(--radius-pill, 999px);
  background: var(--surface-1);
  color: var(--ink);
  font: inherit;
  font-size: var(--text-micro, 0.75rem);
  font-weight: 500;
  cursor: pointer;
  flex-shrink: 0;
  transition: background var(--motion-duration) var(--motion-easing), border-color var(--motion-duration) var(--motion-easing);
}

.sleep-cancel-btn:hover {
  background: var(--surface-hover);
  border-color: var(--border-strong);
}

.sleep-cancel-btn:active:not(:disabled) {
  opacity: 0.78;
}

.sleep-option-list {
  display: grid;
  gap: 0.25rem;
}

.sleep-option {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 0.75rem;
  width: 100%;
  min-height: 2.875rem;
  padding: 0.55rem 0.875rem;
  border: 1px solid transparent;
  border-radius: var(--radius-sm, 10px);
  background: transparent;
  color: var(--ink-secondary);
  font: inherit;
  font-size: var(--text-body, 0.875rem);
  text-align: left;
  cursor: pointer;
  transition:
    background var(--motion-duration) var(--motion-easing),
    border-color var(--motion-duration) var(--motion-easing),
    color var(--motion-duration) var(--motion-easing);
}

.sleep-option:hover {
  background: var(--surface-2);
  color: var(--ink);
}

.sleep-option:active:not(:disabled) {
  background: var(--surface-hover);
  opacity: 0.82;
}

.sleep-option.active {
  background: var(--surface-2);
  border-color: var(--border-strong);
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
  color: var(--ink);
  flex-shrink: 0;
}

@media (max-width: 600px), (pointer: coarse) {
  .sleep-cancel-btn {
    min-height: 2.5rem;
  }

  .sleep-option {
    min-height: 3rem;
  }
}
</style>
