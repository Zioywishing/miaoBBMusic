<script setup lang="ts">
import { onBeforeUnmount, onMounted, ref } from 'vue'
defineProps<{ label: string }>()
const root = ref<HTMLElement>(), open = ref(false)
function close() { open.value = false; root.value?.querySelector('button')?.focus({ preventScroll: true }) }
function outside(event: PointerEvent) { if (!root.value?.contains(event.target as Node)) open.value = false }
onMounted(() => document.addEventListener('pointerdown', outside))
onBeforeUnmount(() => document.removeEventListener('pointerdown', outside))
</script>
<template><div ref="root" class="ui-popover" @keydown.esc.stop.prevent="close"><button type="button" class="ui-icon-button" :aria-label="label" :aria-expanded="open" @click="open = !open"><slot name="trigger">{{ label }}</slot></button><Transition name="popover-motion"><div v-if="open" class="ui-popover-content" @click="close"><slot /></div></Transition></div></template>
<style scoped>.ui-popover{position:relative}.ui-popover-content{position:absolute;z-index:10;top:100%;right:0;min-width:8rem;padding:.25rem;border:1px solid var(--line);border-radius:var(--ui-radius);background:var(--surface);color:var(--ink)}.ui-popover-content :deep(button){width:100%;justify-content:flex-start;border:0}</style>
