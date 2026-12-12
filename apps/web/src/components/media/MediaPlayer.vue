<script setup lang="ts">
import { nextTick, onBeforeUnmount, onMounted, ref, watch } from 'vue'
import { RouterView, useRoute, useRouter } from 'vue-router'
import PlayerView from '@/pages/player/components/PlayerView.vue'
import PlayerPluginList from '@/components/PlayerPluginList.vue'
import { useWebPlayerPage } from '@/pages/player/hooks/useWebPlayerPage'
import { useServices } from '@/services/context'
import { usePlayerStore } from '@/stores/player'
import { registerBackHandler } from '@/app/navigation/back'

const props = defineProps<{ videoId: string; posterUrl?: string }>()
const emit = defineEmits<{ close: [] }>()
const router = useRouter(), route = useRoute(), player = usePlayerStore()
const { vm, actions } = useWebPlayerPage(useServices())
const slot = ref<HTMLElement>(), stage = ref<HTMLElement>(), moving = ref(false)
let animation: Animation | undefined, revision = 0
const entryPath = () => `/video/${encodeURIComponent(props.videoId)}`
function back() { if (player.expanded) void actions.exitFullscreen(); else emit('close') }
const removeBack = registerBackHandler(() => { if (!player.expanded) return false; void actions.exitFullscreen(); return true })

watch(() => player.expanded, async expanded => {
  const element = stage.value, placeholder = slot.value
  if (!element || !placeholder) return
  const current = ++revision, start = element.getBoundingClientRect()
  animation?.cancel()
  moving.value = true
  await nextTick()
  if (current !== revision || !stage.value) return
  const end = expanded ? element.getBoundingClientRect() : placeholder.getBoundingClientRect()
  const style = getComputedStyle(element), time = style.getPropertyValue('--motion-duration').trim()
  const duration = (parseFloat(time) || 0) * (time.endsWith('ms') ? 1 : 1000) * 2
  const frame = (rect: { x: number; y: number; width: number; height: number }, radius: string) => ({ left: `${rect.x}px`, top: `${rect.y}px`, width: `${rect.width}px`, height: `${rect.height}px`, borderRadius: radius })
  const finish = () => { if (current !== revision) return; animation?.cancel(); animation = undefined; moving.value = false; void nextTick(() => stage.value?.querySelector<HTMLElement>('.player-page')?.focus({ preventScroll: true })) }
  if (!duration || !element.animate) { finish(); return }
  // Animate the live stage's bounds; the canvas is never replaced or stretched.
  animation = element.animate([frame(start, expanded ? '.25rem' : '0px'), frame(end, expanded ? '0px' : '.25rem')], { duration, easing: style.getPropertyValue('--motion-easing').trim() || 'ease', fill: 'both' })
  animation.onfinish = finish
}, { flush: 'sync' })
function settle() { revision++; animation?.cancel(); animation = undefined; moving.value = false }
const reducedMotion = window.matchMedia?.('(prefers-reduced-motion: reduce)')
onMounted(() => { window.addEventListener('resize', settle); reducedMotion?.addEventListener('change', settle) })
onBeforeUnmount(() => { settle(); removeBack(); window.removeEventListener('resize', settle); reducedMotion?.removeEventListener('change', settle) })
</script>
<template><div ref="slot" class="media-player-slot"><Teleport to="body" :disabled="!vm.fullscreen && !moving"><div ref="stage" class="media-player-stage" :class="{ expanded: vm.fullscreen || moving }">
  <PlayerView v-if="vm.session" embedded :poster-url="posterUrl" :session="vm.session" :epoch="vm.epoch" :fullscreen="vm.fullscreen" :plugin-detail="!!route.params.pluginId" :output-generation="vm.outputGeneration" :video-width="vm.videoWidth" :video-height="vm.videoHeight" :video-qualities="vm.videoQualities" :audio-qualities="vm.audioQualities" :audio-quality="vm.audioQuality" :quality-pending="vm.qualityPending" :playback-buffering="vm.playbackBuffering" :wait-reason="vm.waitReason" :playback-error="vm.playbackError" :playback-failed="vm.playbackFailed" :desired-playing="vm.desiredPlaying" :volume="vm.volume" :volume-label="vm.volumeLabel" :playback-rate-label="vm.playbackRateLabel" @back="back" @retry="actions.retryPlayback" @toggle="actions.togglePlayback" @seek="actions.seek" @volume="actions.setVolume" @rate="actions.setPlaybackRate" @quality="actions.changeQuality" @audio-quality="actions.changeAudioQuality" @fullscreen="actions.fullscreen" @error="actions.report" @close-plugin="router.replace(entryPath())">
    <template #plugins><PlayerPluginList :entry-path="entryPath()" :nodes="vm.nodes" :apply-nodes="actions.setNodes" /></template>
    <template #plugin-detail><RouterView v-slot="{ Component }"><component :is="Component" v-if="Component" :key="String(route.params.pluginId)" /></RouterView></template>
  </PlayerView>
</div></Teleport></div></template>
<style scoped>
.media-player-slot{position:relative;width:100%;aspect-ratio:16/9;background:#000;border-radius:.25rem}.media-player-stage{position:absolute;inset:0;width:100%;height:100%;overflow:clip;border-radius:.25rem;background:#000;color:#fff}.media-player-stage.expanded{position:fixed;inset:auto;top:0;left:0;width:100vw;height:100dvh;z-index:1000;border-radius:0}
</style>
