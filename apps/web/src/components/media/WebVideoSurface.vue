<script setup lang="ts">
import { computed, onBeforeUnmount, onMounted, ref, watch } from 'vue'
import { useServices } from '@/services/context'

export type VideoAspectRatio = 'fit' | 'fill' | '16:9' | '4:3'

const props = withDefaults(
  defineProps<{
    epoch: number
    outputGeneration?: number
    width?: number
    height?: number
    posterUrl?: string
    fullscreen?: boolean
    sessionKey?: string
    aspectRatio?: VideoAspectRatio
    mirrorHorizontal?: boolean
    audioOnly?: boolean
  }>(),
  {
    aspectRatio: 'fit',
    mirrorHorizontal: false,
    audioOnly: false,
  },
)
defineEmits<{ error: [error: unknown] }>()

const services = useServices()
const canvas = ref<HTMLCanvasElement>()
const painted = ref(false)
let mounted = false
let attached = false

const canvasAspectClass = computed(() => {
  switch (props.aspectRatio) {
    case 'fill':
      return 'aspect-fill'
    case '16:9':
      return 'aspect-16-9'
    case '4:3':
      return 'aspect-4-3'
    default:
      return 'aspect-fit'
  }
})

// The pipeline sets intrinsic dimensions immediately before drawing its first
// frame. Keep the poster until that draw, rather than exposing an empty canvas.
const firstFrame = new MutationObserver(() => {
  if (canvas.value?.width && canvas.value.height) {
    painted.value = true
    firstFrame.disconnect()
  }
})

function observeFirstFrame() {
  if (!canvas.value) return
  firstFrame.disconnect()
  firstFrame.observe(canvas.value, { attributes: true, attributeFilter: ['width', 'height'] })
}

function attach() {
  if (mounted && !attached && props.epoch > 0 && canvas.value) {
    attached = true
    services.webPipeline.attach(canvas.value)
  }
}

watch(() => props.epoch, attach, { flush: 'post' })

watch(
  () => props.sessionKey,
  (next, prev) => {
    if (!next || !prev || next === prev) return
    painted.value = false
    if (canvas.value) {
      canvas.value.width = 0
      canvas.value.height = 0
      observeFirstFrame()
    }
  },
)

onMounted(() => {
  mounted = true
  observeFirstFrame()
  attach()
})

onBeforeUnmount(() => {
  mounted = false
  firstFrame.disconnect()
  if (attached && canvas.value) services.webPipeline.detach(canvas.value)
})
</script>
<template>
  <div
    class="web-video-surface"
    :class="{ fullscreen, 'is-audio-only': audioOnly }"
    :data-frame-ready="painted"
    data-player-media
    aria-label="视频画面"
  >
    <canvas
      ref="canvas"
      width="0"
      height="0"
      :class="[canvasAspectClass, { 'is-mirrored': mirrorHorizontal }]"
      :data-aspect-ratio="aspectRatio"
      :data-mirrored="mirrorHorizontal ? 'true' : 'false'"
    />
    <img
      v-if="posterUrl"
      class="video-poster"
      :class="{ 'is-painted': painted && !audioOnly }"
      :src="posterUrl"
      alt=""
      aria-hidden="true"
    />
  </div>
</template>
<style scoped>
.web-video-surface {
  position: absolute;
  inset: 0;
  display: grid;
  grid-template-columns: minmax(0, 1fr);
  grid-template-rows: minmax(0, 1fr);
  place-items: center;
  min-width: 0;
  min-height: 0;
  overflow: hidden;
  background: #000;
}

canvas {
  display: block;
  min-width: 0;
  min-height: 0;
  max-width: 100%;
  max-height: 100%;
  width: 100%;
  height: 100%;
  object-fit: contain;
}

canvas.aspect-fit {
  min-width: 0;
  min-height: 0;
  max-width: 100%;
  max-height: 100%;
  width: 100%;
  height: 100%;
  object-fit: contain;
}

canvas.aspect-fill {
  width: 100%;
  height: 100%;
  object-fit: cover;
}

canvas.aspect-16-9 {
  aspect-ratio: 16 / 9;
  max-width: 100%;
  max-height: 100%;
  width: auto;
  height: auto;
  object-fit: fill;
}

canvas.aspect-4-3 {
  aspect-ratio: 4 / 3;
  max-width: 100%;
  max-height: 100%;
  width: auto;
  height: auto;
  object-fit: fill;
}

canvas.is-mirrored {
  transform: scaleX(-1);
}

.video-poster {
  position: absolute;
  inset: 0;
  width: 100%;
  height: 100%;
  object-fit: cover;
  pointer-events: none;
  opacity: 1;
  transition: opacity var(--motion-duration) var(--motion-easing);
}

.video-poster.is-painted {
  opacity: 0;
}

.fullscreen .video-poster,
.is-audio-only .video-poster {
  object-fit: contain;
}
</style>
