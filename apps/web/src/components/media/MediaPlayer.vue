<script setup lang="ts">
import { getCurrentInstance, nextTick, onBeforeUnmount, onMounted, ref, watch } from 'vue'
import { RouterView, useRoute, useRouter } from 'vue-router'
import { registerBackHandler } from '@/app/navigation/back'
import PlayerPluginList from '@/components/PlayerPluginList.vue'
import PlayerView from '@/pages/player/components/PlayerView.vue'
import { useWebPlayerPage } from '@/pages/player/hooks/useWebPlayerPage'
import { useServices } from '@/services/context'
import { usePlayerStore } from '@/stores/player'
import type { VideoCardModel, VideoPartModel } from '@/types/app'

const props = withDefaults(
  defineProps<{
    videoId: string
    posterUrl?: string
    parts?: VideoPartModel[]
    nextRelated?: VideoCardModel | null
    autoExpand?: boolean
  }>(),
  {
    parts: () => [],
    nextRelated: null,
    autoExpand: false,
  },
)

const emit = defineEmits<{
  close: []
  selectPart: [partId: string]
  autoExpanded: []
}>()

const router = useRouter()
const route = useRoute()
const player = usePlayerStore()
const instance = getCurrentInstance()
const hasExternalSelectPart =
  typeof instance?.vnode.props?.onSelectPart === 'function' ||
  typeof instance?.vnode.props?.['onSelect-part'] === 'function'

const { vm, actions } = useWebPlayerPage(useServices(), {
  parts: () => props.parts,
  nextRelated: () => props.nextRelated,
  onSelectPart: hasExternalSelectPart
    ? (partId) => {
        emit('selectPart', partId)
      }
    : undefined,
  onNavigateVideo(videoId, options) {
    const query: Record<string, string> = { play: '1' }
    if (options?.partId) query.part = options.partId
    if (options?.keepFullscreen) query.fs = '1'
    void router.push({ path: `/video/${encodeURIComponent(videoId)}`, query })
  },
})

const slot = ref<HTMLElement>()
const stage = ref<HTMLElement>()
const moving = ref(false)
let animation: Animation | undefined
let revision = 0
const entryPath = () => `/video/${encodeURIComponent(props.videoId)}`

function back() {
  if (player.expanded) void actions.exitFullscreen()
  else emit('close')
}

function handleSelectPart(partId: string) {
  void actions.selectPart(partId)
}

function applyAutoExpand() {
  if (!props.autoExpand) return
  if (!player.expanded) void actions.fullscreen()
  emit('autoExpanded')
}

const removeBack = registerBackHandler(() => {
  if (!player.expanded) return false
  void actions.exitFullscreen()
  return true
})

watch(
  () => player.expanded,
  async (expanded) => {
    const element = stage.value
    const placeholder = slot.value
    if (!element || !placeholder) return
    const current = ++revision
    const start = element.getBoundingClientRect()
    animation?.cancel()
    moving.value = true
    await nextTick()
    if (current !== revision || !stage.value) return
    const end = expanded ? element.getBoundingClientRect() : placeholder.getBoundingClientRect()
    const style = getComputedStyle(element)
    const time = style.getPropertyValue('--motion-duration').trim()
    const duration = (parseFloat(time) || 0) * (time.endsWith('ms') ? 1 : 1000) * 2
    const frame = (rect: { x: number; y: number; width: number; height: number }, radius: string) => ({
      left: `${rect.x}px`,
      top: `${rect.y}px`,
      width: `${rect.width}px`,
      height: `${rect.height}px`,
      borderRadius: radius,
    })
    const finish = () => {
      if (current !== revision) return
      animation?.cancel()
      animation = undefined
      moving.value = false
      void nextTick(() => stage.value?.querySelector<HTMLElement>('.player-page')?.focus({ preventScroll: true }))
    }
    if (!duration || !element.animate) {
      finish()
      return
    }
    // Animate the live stage's bounds; the canvas is never replaced or stretched.
    animation = element.animate(
      [frame(start, expanded ? '.25rem' : '0px'), frame(end, expanded ? '0px' : '.25rem')],
      { duration, easing: style.getPropertyValue('--motion-easing').trim() || 'ease', fill: 'both' },
    )
    animation.onfinish = finish
  },
  { flush: 'sync' },
)

function settle() {
  revision++
  animation?.cancel()
  animation = undefined
  moving.value = false
}

watch(
  () => props.autoExpand,
  (expand) => {
    if (expand) applyAutoExpand()
  },
)

const reducedMotion = window.matchMedia?.('(prefers-reduced-motion: reduce)')
onMounted(() => {
  window.addEventListener('resize', settle)
  reducedMotion?.addEventListener('change', settle)
  applyAutoExpand()
})
onBeforeUnmount(() => {
  settle()
  removeBack()
  window.removeEventListener('resize', settle)
  reducedMotion?.removeEventListener('change', settle)
})
</script>

<template>
  <div ref="slot" class="media-player-slot">
    <Teleport to="body" :disabled="!vm.fullscreen && !moving">
      <div ref="stage" class="media-player-stage" :class="{ expanded: vm.fullscreen || moving }">
        <PlayerView
          v-if="vm.session"
          embedded
          :poster-url="posterUrl"
          :session="vm.session"
          :epoch="vm.epoch"
          :fullscreen="vm.fullscreen"
          :plugin-detail="!!route.params.pluginId"
          :output-generation="vm.outputGeneration"
          :video-width="vm.videoWidth"
          :video-height="vm.videoHeight"
          :video-qualities="vm.videoQualities"
          :audio-qualities="vm.audioQualities"
          :audio-quality="vm.audioQuality"
          :quality-pending="vm.qualityPending"
          :playback-buffering="vm.playbackBuffering"
          :wait-reason="vm.waitReason"
          :playback-error="vm.playbackError"
          :playback-failed="vm.playbackFailed"
          :desired-playing="vm.desiredPlaying"
          :volume="vm.volume"
          :volume-label="vm.volumeLabel"
          :rate="vm.rate"
          :playback-rates="vm.playbackRates"
          :playback-rate-label="vm.playbackRateLabel"
          :buffered-ms="vm.bufferedMs"
          :danmaku-items="vm.danmakuItems"
          :danmaku-settings="vm.danmakuSettings"
          :audio-effects="vm.audioEffects"
          :loop-a="vm.loopA"
          :loop-b="vm.loopB"
          :loop-count="vm.loopCount"
          :parts="vm.parts"
          :queue-items="vm.queueItems"
          :current-queue-index="vm.currentQueueIndex"
          :play-mode="vm.playMode"
          :auto-next="vm.autoNext"
          :auto-next-target="vm.autoNextTarget"
          :auto-next-seconds="vm.autoNextSeconds"
          :can-prev="vm.canPrev"
          :can-next="vm.canNext"
          :hud-toast="vm.hudToast"
          @back="back"
          @retry="actions.retryPlayback"
          @toggle="actions.togglePlayback"
          @seek="actions.seek"
          @volume="actions.setVolume"
          @toggle-mute="actions.toggleMute"
          @adjust-volume="actions.adjustVolume"
          @rate="actions.setPlaybackRate"
          @step-rate="actions.stepPlaybackRate"
          @quality="actions.changeQuality"
          @audio-quality="actions.changeAudioQuality"
          @fullscreen="actions.fullscreen"
          @error="actions.report"
          @close-plugin="router.replace(entryPath())"
          @toggle-danmaku="actions.toggleDanmaku"
          @update-danmaku="actions.updateDanmaku"
          @update-audio-effects="actions.updateAudioEffects"
          @set-loop-a="actions.setLoopA()"
          @set-loop-b="actions.setLoopB()"
          @clear-loop="actions.clearLoop"
          @nudge-loop-a="actions.nudgeLoopA"
          @nudge-loop-b="actions.nudgeLoopB"
          @select-part="handleSelectPart"
          @select-queue-item="actions.selectQueueItem"
          @remove-queue-item="actions.removeQueueItem"
          @cycle-play-mode="actions.cyclePlayMode"
          @toggle-auto-next="actions.toggleAutoNext"
          @clear-queue="actions.clearQueue"
          @next-track="actions.playNext"
          @prev-track="actions.playPrev"
          @confirm-auto-next="actions.confirmAutoNext"
          @cancel-auto-next="actions.cancelAutoNext"
        >
          <template #plugins>
            <PlayerPluginList :entry-path="entryPath()" :nodes="vm.nodes" :apply-nodes="actions.setNodes" />
          </template>
          <template #plugin-detail>
            <RouterView v-slot="{ Component }">
              <component :is="Component" v-if="Component" :key="String(route.params.pluginId)" />
            </RouterView>
          </template>
        </PlayerView>
      </div>
    </Teleport>
  </div>
</template>

<style scoped>
.media-player-slot { position: relative; width: 100%; aspect-ratio: 16/9; background: #000; border-radius: 0.25rem; }
.media-player-stage { position: absolute; inset: 0; width: 100%; height: 100%; overflow: clip; border-radius: 0.25rem; background: #000; color: #fff; }
.media-player-stage.expanded { position: fixed; inset: auto; top: 0; left: 0; width: 100vw; height: 100dvh; z-index: 1000; border-radius: 0; }
</style>
