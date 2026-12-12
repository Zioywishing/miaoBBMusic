<script setup lang="ts">
import { ref } from 'vue'

export interface EditorialTabItem {
  value: string | number
  label: string
  badge?: string | number
  disabled?: boolean
}

const props = withDefaults(
  defineProps<{
    modelValue: string | number
    items: ReadonlyArray<EditorialTabItem>
    ariaLabel?: string
    stretch?: boolean
    compact?: boolean
    borderless?: boolean
    disabled?: boolean
  }>(),
  {
    ariaLabel: '',
    stretch: false,
    compact: false,
    borderless: false,
    disabled: false,
  },
)

const emit = defineEmits<{
  'update:modelValue': [value: string | number]
  change: [value: string | number]
}>()

const listEl = ref<HTMLElement>()

function select(item: EditorialTabItem) {
  if (props.disabled || item.disabled) return
  if (item.value === props.modelValue) return
  emit('update:modelValue', item.value)
  emit('change', item.value)
}

function onKeydown(event: KeyboardEvent, index: number) {
  if (props.disabled) return
  const enabledIndices = props.items
    .map((item, idx) => (!item.disabled ? idx : -1))
    .filter((idx) => idx >= 0)
  if (!enabledIndices.length) return

  const currentPos = enabledIndices.indexOf(index)
  let targetIndex: number | null = null

  if (event.key === 'ArrowRight') {
    targetIndex = enabledIndices[(currentPos + 1) % enabledIndices.length] ?? null
  } else if (event.key === 'ArrowLeft') {
    targetIndex = enabledIndices[(currentPos - 1 + enabledIndices.length) % enabledIndices.length] ?? null
  } else if (event.key === 'Home') {
    targetIndex = enabledIndices[0] ?? null
  } else if (event.key === 'End') {
    targetIndex = enabledIndices[enabledIndices.length - 1] ?? null
  }

  if (targetIndex === null) return
  event.preventDefault()
  const item = props.items[targetIndex]
  if (!item) return
  select(item)
  const buttons = listEl.value?.querySelectorAll<HTMLButtonElement>('[role="tab"]')
  buttons?.[targetIndex]?.focus({ preventScroll: true })
}
</script>

<template>
  <div
    ref="listEl"
    class="editorial-tabs"
    :class="{ 'is-stretch': stretch, 'is-compact': compact, 'is-borderless': borderless }"
    role="tablist"
    :aria-label="ariaLabel || undefined"
  >
    <button
      v-for="(item, index) in items"
      :key="String(item.value)"
      type="button"
      role="tab"
      class="editorial-tab"
      :class="{ 'is-active': item.value === modelValue }"
      :aria-selected="item.value === modelValue"
      :tabindex="item.value === modelValue ? 0 : -1"
      :disabled="disabled || item.disabled"
      @click="select(item)"
      @keydown="onKeydown($event, index)"
    >
      <span class="editorial-tab-label">{{ item.label }}</span>
      <span v-if="item.badge !== undefined && item.badge !== ''" class="editorial-tab-badge">{{ item.badge }}</span>
    </button>
  </div>
</template>

<style scoped>
.editorial-tabs {
  display: flex;
  align-items: stretch;
  gap: 1.5rem;
  min-width: 0;
  border-bottom: 1px solid var(--line);
  overflow-x: auto;
  scrollbar-width: none;
}

.editorial-tabs::-webkit-scrollbar {
  display: none;
}

.editorial-tabs.is-borderless {
  border-bottom: 0;
}

.editorial-tabs.is-compact {
  gap: 1.15rem;
}

.editorial-tabs.is-stretch {
  gap: 0;
  overflow-x: visible;
}

.editorial-tab {
  position: relative;
  display: inline-flex;
  align-items: center;
  justify-content: center;
  gap: 0.3rem;
  min-height: 2.75rem;
  padding: 0.5rem 0.2rem;
  border: 0;
  border-radius: 0;
  background: transparent;
  color: var(--muted);
  font-size: 0.85rem;
  font-weight: 450;
  line-height: 1.3;
  white-space: nowrap;
  flex-shrink: 0;
  cursor: pointer;
  transition: color var(--motion-duration) var(--motion-easing), background var(--motion-duration) var(--motion-easing), opacity var(--motion-duration) var(--motion-easing);
}

.editorial-tabs.is-compact .editorial-tab {
  font-size: 0.8rem;
  min-height: 2.5rem;
}

.editorial-tabs.is-stretch .editorial-tab {
  flex: 1 1 auto;
  min-width: 0;
  padding: 0.5rem 0.35rem;
}

.editorial-tab::after {
  content: '';
  position: absolute;
  left: 0;
  right: 0;
  bottom: 0;
  height: 1.5px;
  background: var(--ink);
  transform: scaleX(0);
  transform-origin: center;
  transition: transform var(--motion-duration) var(--motion-easing);
}

.editorial-tab:hover:not(:disabled) {
  background: transparent;
  color: var(--ink);
}

.editorial-tab:active:not(:disabled) {
  background: var(--soft);
  opacity: 0.78;
}

.editorial-tab:focus-visible {
  outline: 2px solid var(--focus);
  outline-offset: -2px;
}

.editorial-tab.is-active {
  color: var(--ink);
  font-weight: 600;
}

.editorial-tab.is-active::after {
  transform: scaleX(1);
}

.editorial-tab:disabled {
  opacity: 0.45;
  cursor: default;
}

.editorial-tab-label {
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.editorial-tab-badge {
  font-size: 0.72rem;
  font-weight: 450;
  color: var(--muted);
  font-variant-numeric: tabular-nums;
}

.editorial-tab.is-active .editorial-tab-badge {
  color: var(--ink);
}

@media (max-width: 600px) {
  .editorial-tabs {
    gap: 1.15rem;
  }

  .editorial-tabs.is-stretch {
    gap: 0;
  }

  .editorial-tab {
    min-height: 2.75rem;
    font-size: 0.82rem;
  }
}
</style>
