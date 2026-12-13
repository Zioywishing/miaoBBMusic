<script setup lang="ts">
import { nextTick, onBeforeUnmount, onMounted, ref } from 'vue'
import { registerBackHandler } from '@/app/navigation/back'
import ModalDialog from '@/components/ModalDialog.vue'
import { SHORTCUT_GROUPS } from '@/pages/player/hooks/usePlayerShortcuts'

const emit = defineEmits<{
  close: []
}>()

const bodyRef = ref<HTMLElement>()

function onWindowKeydown(event: KeyboardEvent) {
  if (event.key !== 'Escape' || event.defaultPrevented) return
  event.preventDefault()
  event.stopPropagation()
  emit('close')
}

const removeBack = registerBackHandler(() => {
  emit('close')
  return true
})

onMounted(() => {
  window.addEventListener('keydown', onWindowKeydown, true)
  void nextTick(() => {
    const dialog = bodyRef.value?.closest('dialog')
    const closeBtn = dialog?.querySelector<HTMLElement>('header button') ?? dialog
    closeBtn?.focus?.({ preventScroll: true })
  })
})

onBeforeUnmount(() => {
  window.removeEventListener('keydown', onWindowKeydown, true)
  removeBack()
})
</script>

<template>
  <ModalDialog class="shortcut-help-dialog" title="快捷键说明" @close="emit('close')">
    <div ref="bodyRef" class="shortcut-groups" data-testid="shortcut-help-dialog">
      <section v-for="group in SHORTCUT_GROUPS" :key="group.title" class="shortcut-group">
        <h3 class="group-title">{{ group.title }}</h3>
        <dl class="shortcut-list">
          <div v-for="item in group.items" :key="item.label" class="shortcut-row">
            <dd class="shortcut-label">{{ item.label }}</dd>
            <dt class="shortcut-keys">
              <template v-for="(key, index) in item.keys" :key="`${item.label}-${key}`">
                <span v-if="index > 0" class="key-sep">/</span>
                <kbd class="keycap">{{ key }}</kbd>
              </template>
            </dt>
          </div>
        </dl>
      </section>
    </div>
  </ModalDialog>
</template>

<style scoped>
:global(dialog.shortcut-help-dialog) {
  width: min(40rem, calc(100% - 2rem));
  max-height: 82dvh;
  background: var(--surface-3);
  border: 1px solid var(--border-strong);
  border-radius: var(--radius-lg, 16px);
  box-shadow: var(--shadow-lg);
}

.shortcut-groups {
  display: grid;
  grid-template-columns: repeat(2, minmax(0, 1fr));
  gap: 1.25rem 1.5rem;
  align-items: start;
}

.shortcut-group {
  display: grid;
  gap: 0.5rem;
  min-width: 0;
}

.group-title {
  margin: 0;
  padding: 0 0.25rem;
  color: var(--muted);
  font-size: var(--text-micro, 0.75rem);
  font-weight: 500;
  letter-spacing: 0.02em;
}

.shortcut-list {
  margin: 0;
  display: grid;
  border: 1px solid var(--border-subtle);
  border-radius: var(--radius-md, 12px);
  background: var(--surface-2);
  overflow: hidden;
}

.shortcut-row {
  position: relative;
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 0.65rem;
  min-height: 2.625rem;
  padding: 0.45rem 0.75rem;
  min-width: 0;
}

.shortcut-row + .shortcut-row::before {
  content: '';
  position: absolute;
  top: 0;
  left: 0.75rem;
  right: 0;
  height: 1px;
  background: var(--border-subtle);
}

.shortcut-label {
  margin: 0;
  color: var(--ink);
  font-size: var(--text-meta, 0.8125rem);
  line-height: 1.4;
  min-width: 0;
}

.shortcut-keys {
  display: inline-flex;
  flex-wrap: wrap;
  align-items: center;
  justify-content: flex-end;
  gap: 0.25rem;
  flex-shrink: 0;
  max-width: 56%;
}

.keycap {
  display: inline-flex;
  align-items: center;
  justify-content: center;
  min-width: 1.6rem;
  padding: 0.15rem 0.45rem;
  border: 1px solid var(--border-strong);
  border-radius: var(--radius-xs, 6px);
  background: var(--surface-1);
  color: var(--ink-secondary);
  font-family: var(--font-mono);
  font-size: var(--text-micro, 0.75rem);
  font-weight: 500;
  line-height: 1.3;
  white-space: nowrap;
}

:global(:root[data-appearance="dark"]) .keycap {
  background: var(--surface-3);
}

@media (prefers-color-scheme: dark) {
  :global(:root[data-appearance="system"]) .keycap {
    background: var(--surface-3);
  }
}

.key-sep {
  color: var(--ink-tertiary);
  font-size: var(--text-micro, 0.75rem);
}

@media (max-width: 639px) {
  :global(dialog.shortcut-help-dialog) {
    width: calc(100% - 1.5rem);
  }

  .shortcut-groups {
    grid-template-columns: 1fr;
    gap: 1rem;
  }

  .shortcut-keys {
    max-width: 60%;
  }
}
</style>
