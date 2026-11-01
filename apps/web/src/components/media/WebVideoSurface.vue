<script setup lang="ts">
import { onBeforeUnmount, onMounted, ref } from 'vue'
import { useServices } from '@/services/context'
defineProps<{ epoch: number; outputGeneration?: number; width?: number; height?: number }>()
defineEmits<{ error: [error: unknown] }>()
const services=useServices(),canvas=ref<HTMLCanvasElement>()
onMounted(()=>{if(canvas.value)services.webPipeline.attach(canvas.value)})
onBeforeUnmount(()=>{if(canvas.value)services.webPipeline.detach(canvas.value)})
</script>
<template><div class="web-video-surface" data-player-media aria-label="视频画面"><canvas ref="canvas" /></div></template>
<style scoped>.web-video-surface{position:absolute;inset:0;background:#000}canvas{display:block;width:100%;height:100%;object-fit:contain}</style>
