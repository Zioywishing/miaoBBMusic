<script setup lang="ts">
import { onBeforeUnmount, onMounted, ref, watch } from 'vue'
import { scrollElementWithinContainer } from '@/utils/scrollSurface'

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
    variant?: 'pill' | 'underline'
    stretch?: boolean
    compact?: boolean
    borderless?: boolean
    disabled?: boolean
  }>(),
  {
    ariaLabel: '',
    variant: 'pill',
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
const hasLeftFade = ref(false)
const hasRightFade = ref(false)
let resizeObserver: ResizeObserver | null = null

function updateScrollFades() {
  const el = listEl.value
  if (!el || props.stretch || el.clientWidth === 0) {
    hasLeftFade.value = false
    hasRightFade.value = false
    return
  }
  const maxScroll = el.scrollWidth - el.clientWidth
  if (maxScroll <= 2) {
    hasLeftFade.value = false
    hasRightFade.value = false
    return
  }
  hasLeftFade.value = el.scrollLeft > 2
  hasRightFade.value = el.scrollLeft < maxScroll - 2
}

function scrollActiveTabIntoView(target?: HTMLElement | null) {
  const el = listEl.value
  if (!el || props.stretch) {
    updateScrollFades()
    return
  }
  const activeEl = target ?? el.querySelector<HTMLElement>('.editorial-tab.is-active')
  if (activeEl) {
    scrollElementWithinContainer(activeEl, el, { inline: 'nearest', paddingInline: 28 })
  }
  updateScrollFades()
}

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
  const targetButton = buttons?.[targetIndex]
  if (targetButton) {
    targetButton.focus({ preventScroll: true })
    scrollActiveTabIntoView(targetButton)
  }
}

watch(
  [() => props.modelValue, () => props.items, () => props.stretch],
  () => {
    scrollActiveTabIntoView()
  },
  { flush: 'post' },
)

onMounted(() => {
  scrollActiveTabIntoView()
  if (typeof window !== 'undefined') {
    window.addEventListener('resize', updateScrollFades, { passive: true })
  }
  if (typeof ResizeObserver !== 'undefined' && listEl.value) {
    resizeObserver = new ResizeObserver(() => updateScrollFades())
    resizeObserver.observe(listEl.value)
  }
})

onBeforeUnmount(() => {
  if (typeof window !== 'undefined') {
    window.removeEventListener('resize', updateScrollFades)
  }
  resizeObserver?.disconnect()
  resizeObserver = null
})
</script>

<template>
  <div
    ref="listEl"
    class="editorial-tabs"
    :class="{
      'is-pill': variant === 'pill',
      'is-underline': variant === 'underline',
      'is-stretch': stretch,
      'is-compact': compact,
      'is-borderless': borderless,
      'has-left-fade': hasLeftFade,
      'has-right-fade': hasRightFade,
    }"
    role="tablist"
    :aria-label="ariaLabel || undefined"
    data-scroll-surface="x"
    @scroll.passive="updateScrollFades"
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
  align-items: center;
  min-width: 0;
  overflow-x: auto;
  overflow-y: clip;
  scrollbar-width: none;
}

.editorial-tabs::-webkit-scrollbar {
  display: none;
}

.editorial-tabs.has-right-fade {
  -webkit-mask-image: linear-gradient(to right, #000 0, #000 calc(100% - 1.75rem), transparent 100%);
  mask-image: linear-gradient(to right, #000 0, #000 calc(100% - 1.75rem), transparent 100%);
}

.editorial-tabs.has-left-fade {
  -webkit-mask-image: linear-gradient(to right, transparent 0, #000 1.75rem, #000 100%);
  mask-image: linear-gradient(to right, transparent 0, #000 1.75rem, #000 100%);
}

.editorial-tabs.has-left-fade.has-right-fade {
  -webkit-mask-image: linear-gradient(to right, transparent 0, #000 1.5rem, #000 calc(100% - 1.5rem), transparent 100%);
  mask-image: linear-gradient(to right, transparent 0, #000 1.5rem, #000 calc(100% - 1.5rem), transparent 100%);
}

/* ── Pill Variant (v3 Default) ─────────────────────────────────────────── */
.editorial-tabs.is-pill {
  gap: 0.35rem;
  padding: 0.15rem 0;
  border-bottom: 0;
}

.editorial-tabs.is-pill.is-compact {
  gap: 0.25rem;
}

.editorial-tabs.is-pill.is-stretch {
  gap: 0.2rem;
  padding: 0.2rem;
  background: var(--surface-2);
  border: 1px solid var(--border-subtle);
  border-radius: var(--radius-pill, 999px);
  overflow-x: visible;
}

.editorial-tabs.is-pill .editorial-tab {
  position: relative;
  display: inline-flex;
  align-items: center;
  justify-content: center;
  gap: 0.3rem;
  min-height: 2.125rem;
  padding: 0 0.875rem;
  border: 1px solid transparent;
  border-radius: var(--radius-pill, 999px);
  background: transparent;
  color: var(--muted);
  font-size: var(--text-meta, 0.8125rem);
  font-weight: 500;
  line-height: 1.3;
  white-space: nowrap;
  flex-shrink: 0;
  cursor: pointer;
  transition:
    color var(--motion-duration) var(--motion-easing),
    background var(--motion-duration) var(--motion-easing),
    border-color var(--motion-duration) var(--motion-easing),
    box-shadow var(--motion-duration) var(--motion-easing),
    opacity var(--motion-duration) var(--motion-easing);
}

.editorial-tabs.is-pill.is-compact .editorial-tab {
  min-height: 2rem;
  padding: 0 0.75rem;
  font-size: 0.8rem;
}

.editorial-tabs.is-pill.is-stretch .editorial-tab {
  flex: 1 1 auto;
  min-width: 0;
  padding: 0 0.65rem;
}

.editorial-tabs.is-pill .editorial-tab:hover:not(:disabled):not(.is-active) {
  color: var(--ink);
  background: var(--surface-2);
}

.editorial-tabs.is-pill.is-stretch .editorial-tab:hover:not(:disabled):not(.is-active) {
  background: var(--surface-hover);
}

.editorial-tabs.is-pill .editorial-tab.is-active {
  background: var(--surface-1);
  color: var(--ink);
  font-weight: 600;
  border-color: var(--border-subtle);
  box-shadow: var(--shadow-sm);
}

:root[data-appearance="dark"] .editorial-tabs.is-pill .editorial-tab.is-active {
  background: var(--surface-2);
  border-color: var(--border-subtle);
  box-shadow: none;
}

:root[data-appearance="dark"] .editorial-tabs.is-pill.is-stretch .editorial-tab.is-active {
  background: var(--surface-3);
  border-color: var(--border-strong);
}

@media (prefers-color-scheme: dark) {
  :root[data-appearance="system"] .editorial-tabs.is-pill .editorial-tab.is-active {
    background: var(--surface-2);
    border-color: var(--border-subtle);
    box-shadow: none;
  }

  :root[data-appearance="system"] .editorial-tabs.is-pill.is-stretch .editorial-tab.is-active {
    background: var(--surface-3);
    border-color: var(--border-strong);
  }
}

/* ── Underline Variant (Refined v3) ────────────────────────────────────── */
.editorial-tabs.is-underline {
  align-items: stretch;
  gap: 1.4rem;
  border-bottom: 1px solid var(--border-subtle);
}

.editorial-tabs.is-underline.is-borderless {
  border-bottom: 0;
}

.editorial-tabs.is-underline.is-compact {
  gap: 1.05rem;
}

.editorial-tabs.is-underline.is-stretch {
  gap: 0;
  overflow-x: visible;
}

.editorial-tabs.is-underline .editorial-tab {
  position: relative;
  display: inline-flex;
  align-items: center;
  justify-content: center;
  gap: 0.3rem;
  min-height: 2.5rem;
  padding: 0.45rem 0.15rem;
  border: 0;
  border-radius: 0;
  background: transparent;
  color: var(--muted);
  font-size: var(--text-body, 0.875rem);
  font-weight: 450;
  line-height: 1.3;
  white-space: nowrap;
  flex-shrink: 0;
  cursor: pointer;
  transition:
    color var(--motion-duration) var(--motion-easing),
    opacity var(--motion-duration) var(--motion-easing);
}

.editorial-tabs.is-underline.is-compact .editorial-tab {
  font-size: var(--text-meta, 0.8125rem);
  min-height: 2.35rem;
}

.editorial-tabs.is-underline.is-stretch .editorial-tab {
  flex: 1 1 auto;
  min-width: 0;
  padding: 0.45rem 0.35rem;
}

.editorial-tabs.is-underline .editorial-tab::after {
  content: '';
  position: absolute;
  left: 0;
  right: 0;
  bottom: 0;
  height: 2px;
  border-radius: var(--radius-pill, 999px);
  background: var(--ink);
  transform: scaleX(0);
  transform-origin: center;
  transition: transform var(--motion-duration) var(--motion-easing);
}

.editorial-tabs.is-underline .editorial-tab:hover:not(:disabled) {
  color: var(--ink);
}

.editorial-tabs.is-underline .editorial-tab.is-active {
  color: var(--ink);
  font-weight: 600;
}

.editorial-tabs.is-underline .editorial-tab.is-active::after {
  transform: scaleX(1);
}

/* ── Shared States & Badge ─────────────────────────────────────────────── */
.editorial-tab:active:not(:disabled) {
  opacity: 0.78;
}

.editorial-tab:focus-visible {
  outline: 2px solid var(--focus);
  outline-offset: 2px;
}

.editorial-tabs.is-underline .editorial-tab:focus-visible {
  outline-offset: -2px;
}

.editorial-tab:disabled {
  opacity: 0.42;
  cursor: default;
}

.editorial-tab-label {
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.editorial-tab-badge {
  font-size: var(--text-micro, 0.75rem);
  font-weight: 450;
  color: var(--muted);
  font-variant-numeric: tabular-nums;
}

.editorial-tab.is-active .editorial-tab-badge {
  color: var(--ink-secondary);
}

@media (max-width: 600px), (pointer: coarse) {
  .editorial-tabs.is-pill .editorial-tab,
  .editorial-tabs.is-pill.is-compact .editorial-tab,
  .editorial-tabs.is-underline .editorial-tab {
    min-height: 2.5rem;
  }

  .editorial-tabs.is-underline {
    gap: 1.15rem;
  }

  .editorial-tabs.is-underline.is-stretch {
    gap: 0;
  }
}
</style>
