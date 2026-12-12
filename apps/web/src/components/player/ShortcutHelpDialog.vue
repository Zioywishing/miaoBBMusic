<script setup lang="ts">
import ModalDialog from '@/components/ModalDialog.vue'
import { SHORTCUT_GROUPS } from '@/pages/player/hooks/usePlayerShortcuts'

const emit = defineEmits<{
  close: []
}>()
</script>

<template>
  <ModalDialog title="快捷键" @close="emit('close')">
    <div class="shortcut-groups">
      <section v-for="group in SHORTCUT_GROUPS" :key="group.title" class="shortcut-group">
        <h3 class="group-title">{{ group.title }}</h3>
        <dl class="shortcut-list">
          <div v-for="item in group.items" :key="item.label" class="shortcut-row">
            <dt class="shortcut-keys">
              <template v-for="(key, index) in item.keys" :key="`${item.label}-${key}`">
                <span v-if="index > 0" class="key-sep">/</span>
                <kbd class="keycap">{{ key }}</kbd>
              </template>
            </dt>
            <dd class="shortcut-label">{{ item.label }}</dd>
          </div>
        </dl>
      </section>
    </div>
  </ModalDialog>
</template>

<style scoped>
.shortcut-groups {
  display: grid;
  gap: 1.25rem;
}

.shortcut-group {
  display: grid;
  gap: 0.5rem;
}

.group-title {
  margin: 0;
  color: var(--muted);
  font-size: 0.75rem;
  font-weight: 500;
  letter-spacing: 0.03em;
}

.shortcut-list {
  margin: 0;
  display: grid;
}

.shortcut-row {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 1rem;
  min-height: 2.5rem;
  padding: 0.35rem 0;
  border-bottom: 1px solid var(--line);
}

.shortcut-row:last-child {
  border-bottom: 0;
}

.shortcut-keys {
  display: inline-flex;
  align-items: center;
  gap: 0.3rem;
  flex-shrink: 0;
}

.keycap {
  display: inline-flex;
  align-items: center;
  justify-content: center;
  min-width: 1.7rem;
  padding: 0.15rem 0.45rem;
  border: 1px solid var(--line);
  border-radius: var(--ui-radius, 0.25rem);
  background: var(--soft);
  color: var(--ink);
  font-family: ui-monospace, SFMono-Regular, Menlo, Monaco, Consolas, monospace;
  font-size: 0.75rem;
  line-height: 1.3;
}

.key-sep {
  color: var(--muted);
  font-size: 0.7rem;
}

.shortcut-label {
  margin: 0;
  color: var(--ink);
  font-size: 0.82rem;
  text-align: right;
}
</style>
