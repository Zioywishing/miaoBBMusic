<script setup lang="ts">
import ModalDialog from '@/components/ModalDialog.vue'
defineProps<{ title: string }>()
const emit = defineEmits<{ close: [] }>()
</script>
<template><ModalDialog class="ui-drawer" :title="title" @close="emit('close')"><slot /></ModalDialog></template>
<style>dialog.ui-drawer[open] { inset: 0 0 0 auto; margin: 0; width: min(24rem, 90vw); height: 100dvh; max-height: none; border-radius: 0; border-width: 0 0 0 1px; }</style>
