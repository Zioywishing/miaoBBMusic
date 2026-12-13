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
  width: min(38rem, calc(100% - 2rem));
  max-height: 82dvh;
  background: var(--surface);
  border: 1px solid var(--line);
  box-shadow: 0 12px 36px rgba(0, 0, 0, 0.14);
}

:global(:root[data-appearance="dark"] dialog.shortcut-help-dialog) {
  box-shadow: 0 16px 48px rgba(0, 0, 0, 0.55);
}

@media (prefers-color-scheme: dark) {
  :global(:root[data-appearance="system"] dialog.shortcut-help-dialog) {
    box-shadow: 0 16px 48px rgba(0, 0, 0, 0.55);
  }
}

.shortcut-groups {
  display: grid;
  grid-template-columns: repeat(2, minmax(0, 1fr));
  gap: 1.5rem 2.25rem;
  align-items: start;
}

.shortcut-group {
  display: grid;
  gap: 0.4rem;
  min-width: 0;
}

.group-title {
  margin: 0;
  color: var(--muted);
  font-size: 0.74rem;
  font-weight: 500;
  letter-spacing: 0.04em;
}

.shortcut-list {
  margin: 0;
  display: grid;
}

.shortcut-row {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 0.65rem;
  min-height: 2.35rem;
  padding: 0.35rem 0;
  border-bottom: 1px solid var(--line);
  min-width: 0;
}

.shortcut-row:last-child {
  border-bottom: 0;
}

.shortcut-label {
  margin: 0;
  color: var(--ink);
  font-size: 0.82rem;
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
  min-width: 1.55rem;
  padding: 0.14rem 0.4rem;
  border-radius: var(--ui-radius, 0.25rem);
  background: var(--soft);
  color: var(--muted);
  font-family: ui-monospace, SFMono-Regular, Menlo, Monaco, Consolas, monospace;
  font-size: 0.72rem;
  line-height: 1.3;
  white-space: nowrap;
}

.key-sep {
  color: var(--muted);
  font-size: 0.68rem;
}

@media (max-width: 639px) {
  :global(dialog.shortcut-help-dialog) {
    width: calc(100% - 1.5rem);
  }

  .shortcut-groups {
    grid-template-columns: 1fr;
    gap: 1.25rem;
  }

  .shortcut-keys {
    max-width: 60%;
  }
}
</style>
