<script setup lang="ts">
import { onMounted, onBeforeUnmount, ref } from 'vue'
import { UiIconButton } from '@/components/ui/controls'
import { X } from '@lucide/vue'
defineProps<{ title: string }>()
const emit = defineEmits<{ close: [] }>()
const panel = ref<HTMLDialogElement>()
let previous: Element | null = null
onMounted(() => { previous = document.activeElement; panel.value?.showModal() })
onBeforeUnmount(() => {
  const element = panel.value
  const restore = () => { if (previous instanceof HTMLElement && previous.isConnected && !previous.closest('[inert]')) previous.focus({ preventScroll: true }) }
  if (!element?.isConnected) { restore(); return }
  const observer = new MutationObserver(() => { if (!element.isConnected) { observer.disconnect(); restore() } })
  // The dialog stays in the top layer through its leave transition. Removing
  // it closes it natively; closing here would skip the animation entirely.
  observer.observe(document.documentElement, { childList: true, subtree: true })
})
</script>
<template><dialog ref="panel" aria-modal="true" :aria-label="title" @cancel.prevent="emit('close')" @click="event => { if (event.target === panel) emit('close') }"><div class="dialog-body"><header><h2>{{ title }}</h2><UiIconButton aria-label="关闭" @click="emit('close')"><X /></UiIconButton></header><slot /></div></dialog></template>
<style scoped>
dialog { width: min(27rem, calc(100% - 2rem)); max-height: 85dvh; margin: auto; padding: 0; overflow: auto; color: var(--ink); background: var(--surface); border: 1px solid var(--line); border-radius: .4rem; }dialog::backdrop { background: #0004; }.dialog-body { padding: 1.5rem; }header { display: flex; align-items: center; justify-content: space-between; gap: 1rem; margin-bottom: 1.25rem; }header button { margin: -.5rem -.5rem -.5rem 0; }
</style>
