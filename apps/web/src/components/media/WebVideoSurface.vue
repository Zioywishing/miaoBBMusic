<script setup lang="ts">
import { onBeforeUnmount, onMounted, ref, watch } from 'vue'
import { useServices } from '@/services/context'
const props = defineProps<{ epoch: number; outputGeneration?: number; width?: number; height?: number; posterUrl?: string; fullscreen?: boolean }>()
defineEmits<{ error: [error: unknown] }>()
const services=useServices(),canvas=ref<HTMLCanvasElement>(),painted=ref(false)
let mounted=false,attached=false
// The pipeline sets intrinsic dimensions immediately before drawing its first
// frame. Keep the poster until that draw, rather than exposing an empty canvas.
const firstFrame=new MutationObserver(()=>{if(canvas.value?.width&&canvas.value.height){painted.value=true;firstFrame.disconnect()}})
function attach(){if(mounted&&!attached&&props.epoch>0&&canvas.value){attached=true;services.webPipeline.attach(canvas.value)}}
watch(()=>props.epoch,attach,{flush:'post'})
onMounted(()=>{mounted=true;if(canvas.value)firstFrame.observe(canvas.value,{attributes:true,attributeFilter:['width','height']});attach()})
onBeforeUnmount(()=>{mounted=false;firstFrame.disconnect();if(attached&&canvas.value)services.webPipeline.detach(canvas.value)})
</script>
<template><div class="web-video-surface" :class="{ fullscreen }" :data-frame-ready="painted" data-player-media aria-label="视频画面"><canvas ref="canvas" width="0" height="0" /><img v-if="posterUrl" class="video-poster" :class="{ 'is-painted': painted }" :src="posterUrl" alt="" aria-hidden="true" /></div></template>
<style scoped>.web-video-surface{position:absolute;inset:0;background:#000}canvas{display:block;width:100%;height:100%;object-fit:contain}.video-poster{position:absolute;inset:0;width:100%;height:100%;object-fit:cover;pointer-events:none;opacity:1;transition:opacity var(--motion-duration) var(--motion-easing)}.video-poster.is-painted{opacity:0}.fullscreen .video-poster{object-fit:contain}</style>
