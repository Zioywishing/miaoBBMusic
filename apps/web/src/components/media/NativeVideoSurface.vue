<script setup lang="ts">
import { onBeforeUnmount, onMounted, ref, watch } from 'vue'
import { SharedTextureDisplay } from '@/components/media/SharedTextureDisplay'
import { useServices } from '@/services/context'
const props = defineProps<{ epoch: number; outputGeneration?: number; width?: number; height?: number }>()
const emit = defineEmits<{ error: [error: unknown] }>()
const services = useServices()
const desktop = !!window.miaoNative
const surface = ref<HTMLElement>()
const canvas = ref<HTMLCanvasElement>()
let observer: ResizeObserver | undefined
let mounted = false, generation = 0, outputGeneration = 0, acceptedEpoch = 0
let display: SharedTextureDisplay | undefined
function resetDisplay() { ++generation }
let failedEpoch = -1
function fail(error: unknown) {
  emit('error', error)
  if (failedEpoch !== acceptedEpoch) { failedEpoch = acceptedEpoch; void services.nativePlayer.reportOutputFailure(error instanceof Error ? error.message : String(error)).catch(() => {}) }
}
let unsubscribeVideo: (() => void) | undefined
async function frame(texture: { getVideoFrame(): VideoFrame }, metadata: { generation: number; epoch: string; color?: number[] }) {
  // Electron's native wrapper creates the DOM VideoFrame in the page realm,
  // matching its managed shared-texture API. No cross-world frame transfer.
  let frame: VideoFrame | undefined
  let current = generation
  try {
    if (!mounted || !display) return
    const incomingGeneration = Number(metadata.generation ?? 0), epoch = Number(metadata.epoch ?? 0)
    if (incomingGeneration < outputGeneration || incomingGeneration < (props.outputGeneration ?? 0)) return
    if (incomingGeneration > outputGeneration) { outputGeneration = incomingGeneration; acceptedEpoch = 0; resetDisplay() }
    const expectedEpoch = incomingGeneration === (props.outputGeneration ?? 0) ? props.epoch : 0
    if (epoch < Math.max(expectedEpoch, acceptedEpoch)) return
    if (epoch > acceptedEpoch) { acceptedEpoch = epoch; resetDisplay() }
    current = generation
    // The raw GPU frame keeps its color description. The canvas is only
    // a compositor sink; Native schedules frames and owns the content clock.
    frame = texture.getVideoFrame()
    const transfer = metadata.color?.[1]
    await display.render(frame, transfer === 16 || transfer === 18)
  } catch (error) { if (mounted && current === generation) fail(error) }
  finally { frame?.close() }
}
function layout() {
  if (!mounted || !surface.value) return
  const box = surface.value.getBoundingClientRect()
  void services.nativePlayer.layout({ x: box.x, y: box.y, width: box.width, height: box.height, visible: true }).catch(error => emit('error', error))
}
onMounted(() => {
  mounted = true; if (desktop && canvas.value) display = new SharedTextureDisplay(canvas.value); resetDisplay(); unsubscribeVideo = window.miaoNative?.subscribeVideo?.(frame)
  observer = new ResizeObserver(layout); if (surface.value) observer.observe(surface.value)
  void services.nativePlayer.attachVideo().then(layout).catch(error => emit('error', error))
})
watch(() => [props.outputGeneration, props.epoch], () => {
  const next = props.outputGeneration ?? 0
  if (next > outputGeneration) { outputGeneration = next; acceptedEpoch = props.epoch; resetDisplay() }
  else if (next === outputGeneration && props.epoch > acceptedEpoch) { acceptedEpoch = props.epoch; resetDisplay() }
})
watch(() => [props.width, props.height], layout)
onBeforeUnmount(() => {
  mounted = false; ++generation; observer?.disconnect(); unsubscribeVideo?.()
  display?.close(); display = undefined
  void services.nativePlayer.detachVideo().catch(error => emit('error', error))
})
</script>
<template><div ref="surface" class="native-player-surface" :class="{ desktop }" data-player-media aria-label="原生视频画面"><canvas v-if="desktop" ref="canvas" /></div></template>
<style scoped>.native-player-surface { position: absolute; inset: 0; width: 100%; height: 100%; background: transparent; } .native-player-surface.desktop { background: #000; } canvas { width: 100%; height: 100%; object-fit: contain; }</style>
