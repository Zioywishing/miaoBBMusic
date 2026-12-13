<script setup lang="ts">
import ModalDialog from '@/components/ModalDialog.vue'
defineProps<{ title: string }>()
const emit = defineEmits<{ close: [] }>()
</script>
<template>
  <ModalDialog class="ui-drawer" :title="title" swipe-dismiss @close="emit('close')">
    <slot />
  </ModalDialog>
</template>
<style>
dialog.ui-drawer[open] {
  inset: 0 0 0 auto;
  margin: 0;
  width: min(26rem, 90vw);
  max-width: none;
  height: 100dvh;
  max-height: none;
  background: var(--surface-1);
  border: 1px solid var(--border-subtle);
  border-width: 0 0 0 1px;
  border-radius: var(--radius-lg, 16px) 0 0 var(--radius-lg, 16px);
  box-shadow: var(--shadow-lg);
}

@media (max-width: 600px) {
  dialog.ui-drawer[open] {
    inset: auto 0 0 0;
    width: 100%;
    max-width: none;
    height: 82dvh;
    max-height: 82dvh;
    background: var(--surface-1);
    border: 1px solid var(--border-subtle);
    border-width: 1px 0 0 0;
    border-radius: var(--radius-lg, 16px) var(--radius-lg, 16px) 0 0;
    box-shadow: var(--shadow-lg);
    padding-bottom: env(safe-area-inset-bottom, 0px);
  }
}
</style>
