<script setup lang="ts">
import ModalDialog from '@/components/ModalDialog.vue'
defineProps<{ title: string }>()
const emit = defineEmits<{ close: [] }>()
</script>
<template><ModalDialog class="ui-drawer" :title="title" swipe-dismiss @close="emit('close')"><slot /></ModalDialog></template>
<style>
dialog.ui-drawer[open] { inset: 0 0 0 auto; margin: 0; width: min(24rem, 90vw); height: 100dvh; max-height: none; border-radius: 0; border-width: 0 0 0 1px; }
@media (max-width: 600px) {
  dialog.ui-drawer[open] {
    inset: auto 0 0 0;
    width: 100%;
    height: auto;
    max-height: 82dvh;
    border-radius: .75rem .75rem 0 0;
    border-width: 1px 0 0 0;
    padding-bottom: env(safe-area-inset-bottom, 0px);
  }
}
</style>
