<script setup lang="ts">
import { computed, nextTick, onBeforeUnmount, onMounted, ref, watch } from 'vue'
import { ArrowLeft, Maximize2, Pause, Play, Volume2, VolumeX, MoreHorizontal, X } from '@lucide/vue'
import WebVideoSurface from '@/components/media/WebVideoSurface.vue'
interface PlayerSessionView { sessionId: string; title: string; positionMs: number; durationMs: number; positionLabel: string; durationLabel: string; quality: number; qualityLabel: string }
import { registerBackHandler } from '@/app/navigation/back'
const props = withDefaults(defineProps<{ session: PlayerSessionView; epoch: number; outputGeneration?: number; videoWidth?: number; videoHeight?: number; videoQualities?: { value: number; label: string }[]; audioQualities?: { value: number; label: string }[]; audioQuality?: number; qualityPending?: boolean; playbackBuffering: boolean; waitReason?: string; playbackError?: string; playbackFailed?: boolean; covered?: boolean; desiredPlaying?: boolean; volume: number; volumeLabel: string; playbackRateLabel: string }>(), { desiredPlaying: false })
const emit = defineEmits<{ back: []; retry: []; toggle: []; quality: [value: number]; audioQuality: [value: number]; seek: [value: number]; volume: [value: number]; playbackRate: []; fullscreen: []; error: [error: unknown] }>()
const root = ref<HTMLElement>()
const panel = ref<HTMLElement>()
const pluginButton = ref<HTMLButtonElement>()
const sidebar = ref(false)
const visible = ref(true)
let hideTimer: ReturnType<typeof setTimeout> | undefined
const playing = computed(() => props.desiredPlaying)
const showControls = computed(() => visible.value || !playing.value || props.playbackBuffering || !!props.playbackError || sidebar.value)
function reveal() {
  visible.value = true
  clearTimeout(hideTimer)
  if (playing.value && !sidebar.value) hideTimer = setTimeout(() => {
    if (!root.value?.querySelector('.overlay-controls:focus-within')) visible.value = false
  }, 2400)
}
async function openSidebar() { sidebar.value = true; reveal(); await nextTick(); panel.value?.querySelector<HTMLButtonElement>('button')?.focus() }
function closeSidebar() { sidebar.value = false; reveal(); pluginButton.value?.focus() }
function documentKeydown(event:KeyboardEvent){if(event.key==='Escape'&&!event.defaultPrevented&&sidebar.value&&!props.covered&&!document.querySelector('dialog[open]')){event.preventDefault();closeSidebar()}}
function keydown(event: KeyboardEvent) {
  if(props.covered)return
  if (event.key === 'Escape' && sidebar.value) { event.preventDefault(); closeSidebar(); return }
  if (sidebar.value) {
    if (event.key === 'Tab') {
      const items = panel.value?.querySelectorAll<HTMLElement>('button:not(:disabled), input:not(:disabled), select:not(:disabled), a[href]')
      if (items?.length) {
        const first = items[0]!, last = items[items.length - 1]!
        if (event.shiftKey && document.activeElement === first) { event.preventDefault(); last.focus() }
        else if (!event.shiftKey && document.activeElement === last) { event.preventDefault(); first.focus() }
      }
    }
    return
  }
  if ((event.target as HTMLElement).matches('input, select, button, a')) return
  if ([' ', 'k', 'ArrowLeft', 'ArrowRight', 'f'].includes(event.key)) {
    event.preventDefault(); reveal()
    if (event.key === ' ' || event.key === 'k') emit('toggle')
    if (event.key === 'ArrowLeft') emit('seek', Math.max(0, props.session.positionMs - 10000))
    if (event.key === 'ArrowRight') emit('seek', Math.min(props.session.durationMs, props.session.positionMs + 10000))
    if (event.key === 'f') emit('fullscreen')
  }
}
watch(playing, reveal)
watch(()=>props.covered,async covered=>{if(!covered&&sidebar.value){await nextTick();panel.value?.querySelector<HTMLButtonElement>('button')?.focus()}})
watch(() => props.session.sessionId, () => { sidebar.value = false; reveal() })
onMounted(() => { document.addEventListener('keydown',documentKeydown);root.value?.focus({ preventScroll: true }); reveal() })
const removeBackHandler = registerBackHandler(() => { if (props.covered || !sidebar.value) return false; closeSidebar(); return true })
onBeforeUnmount(() => { document.removeEventListener('keydown',documentKeydown);clearTimeout(hideTimer); removeBackHandler() })
</script>
<template>
  <section ref="root" class="player-page" :inert="covered" :class="{ 'controls-hidden': !showControls }" tabindex="0" aria-label="视频播放器" @pointermove="reveal" @pointerdown="reveal" @keydown="keydown" @focusin="reveal">
    <WebVideoSurface :epoch="epoch" :output-generation="outputGeneration" :width="videoWidth" :height="videoHeight" @click="emit('toggle')" @dblclick="emit('fullscreen')" @error="emit('error', $event)" />
    <div class="overlay-top" :inert="!showControls"><button class="player-button" aria-label="返回" @click="emit('back')"><ArrowLeft /></button><span>{{ session.title }}</span></div>
    <div v-if="playbackBuffering" class="buffering" role="status"><span class="spinner"></span><span>{{ waitReason || '正在加载音视频' }}</span></div>
    <button v-else-if="!playing && !playbackFailed && !sidebar" class="center-play" aria-label="播放" @click="emit('toggle')"><Play fill="currentColor" /></button>
    <div v-if="playbackError" class="playback-error" role="alert"><span>{{ playbackError }}</span><button v-if="playbackFailed" @click="emit('retry')">重试</button></div>
    <div class="overlay-controls" :inert="!showControls" @pointerdown.stop>
      <input class="timeline" type="range" min="0" :max="session.durationMs" :value="session.positionMs" step="1000" aria-label="播放进度" :aria-valuetext="`${session.positionLabel} / ${session.durationLabel}`" @change="emit('seek', Number(($event.target as HTMLInputElement).value))" />
      <div class="control-row"><button class="player-button" :aria-label="playing ? '暂停' : '播放'" @click="emit('toggle')"><Pause v-if="playing" /><Play v-else /></button><span class="time">{{ session.positionLabel }}<span class="total-time"> / {{ session.durationLabel }}</span></span><div class="spacer"></div><label class="volume"><button class="player-button" :aria-label="volume > 0 ? '静音' : '取消静音'" @click="emit('volume', volume > 0 ? 0 : 1)"><Volume2 v-if="volume > 0" /><VolumeX v-else /></button><input type="range" min="0" max="1" step="0.05" :value="volume" aria-label="音量" @input="emit('volume', Number(($event.target as HTMLInputElement).value))" /></label><select class="player-select quality" aria-label="分辨率" :disabled="qualityPending || !videoQualities?.length" :value="session.quality" @change="emit('quality', Number(($event.target as HTMLSelectElement).value))"><option v-if="!videoQualities?.length" :value="session.quality">{{ session.qualityLabel }}</option><option v-for="item in videoQualities" :key="item.value" :value="item.value">{{ item.label }}</option></select><select class="player-select audio-quality" aria-label="音轨质量" :disabled="qualityPending || !audioQualities?.length" :value="audioQuality" @change="emit('audioQuality', Number(($event.target as HTMLSelectElement).value))"><option v-if="!audioQualities?.length" :value="audioQuality">音质</option><option v-for="item in audioQualities" :key="item.value" :value="item.value">{{ item.label }}</option></select><span v-if="qualityPending" class="quality-pending" role="status">切换中</span><button class="player-button speed" aria-label="切换播放速度" @click="emit('playbackRate')">{{ playbackRateLabel }}</button><button ref="pluginButton" class="player-button" aria-label="插件列表" :aria-expanded="sidebar" @click="openSidebar"><MoreHorizontal /></button><button class="player-button" aria-label="全屏" @click="emit('fullscreen')"><Maximize2 /></button></div>
    </div>
    <Transition name="fade"><button v-if="sidebar" class="sidebar-dismiss" tabindex="-1" aria-label="关闭插件列表" @click="closeSidebar"></button></Transition><Transition name="panel"><aside v-if="sidebar" ref="panel" class="plugin-panel" role="dialog" aria-modal="true" aria-label="播放器插件"><header><h2>插件</h2><button class="icon-button" aria-label="关闭插件" @click="closeSidebar"><X /></button></header><slot name="plugins" /></aside></Transition>
  </section>
</template>
<style scoped>
.player-page { position: fixed; inset: 0; width: 100%; height: 100dvh; overflow: hidden; outline: none; color: white; background: transparent; }.overlay-top { position: absolute; z-index: 2; top: 0; left: 0; right: 0; display: flex; align-items: center; gap: 1rem; padding: max(.75rem, env(safe-area-inset-top)) 1rem .75rem; background: linear-gradient(#0005, transparent); }.overlay-top > span { max-width: 70%; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; font-size: .8rem; opacity: .8; }.player-button { min-width: 2.5rem; min-height: 2.5rem; padding: .5rem; border: 0; color: white; background: transparent; font-size: .75rem; }.player-button:hover { background: #ffffff1c; }.player-button svg { width: 1.25rem; height: 1.25rem; }.overlay-controls { position: absolute; z-index: 2; bottom: 0; left: 0; right: 0; padding: 2rem max(1.5rem, env(safe-area-inset-right)) max(.75rem, env(safe-area-inset-bottom)); background: linear-gradient(transparent, #0008); }.timeline { display: block; width: 100%; height: 1rem; margin: 0 0 .35rem; accent-color: #fff; cursor: pointer; }.control-row { display: flex; gap: .5rem; align-items: center; }.time { display: inline-block; width: 7rem; color: #eee; font-size: .75rem; white-space: nowrap; font-variant-numeric: tabular-nums; }.spacer { flex: 1; }.volume { display: flex; align-items: center; }.volume input { width: 4.5rem; accent-color: white; }.center-play { position: absolute; z-index: 2; inset: 50% auto auto 50%; transform: translate(-50%, -50%); width: 4rem; height: 4rem; padding: 0; color: #fff; background: #0004; border: 0; border-radius: 50%; }.center-play svg { width: 1.8rem; height: 1.8rem; }.buffering { position: absolute; inset: 0; display: grid; place-items: center; pointer-events: none; }.spinner { width: 2rem; height: 2rem; border: 2px solid #ffffff40; border-top-color: white; border-radius: 50%;  }.playback-error { position: absolute; z-index: 4; top: 5rem; left: 50%; transform: translateX(-50%); display: flex; align-items: center; gap: 1rem; width: max-content; max-width: 85%; padding: .75rem 1rem; background: #191919e8; color: #eee; border-radius: .25rem; font-size: .8rem; }.playback-error button { flex-shrink: 0; white-space: nowrap; background: transparent; border-color: #ffffff55; color: white; }.overlay-top, .overlay-controls { transition: opacity var(--motion-duration) var(--motion-easing); }.controls-hidden { cursor: none; }.controls-hidden .overlay-top, .controls-hidden .overlay-controls { opacity: 0; pointer-events: none; }
.player-select { max-width: 9rem; min-height: 2.5rem; padding: .25rem; border: 0; border-radius: 0; color: white; background: transparent; font-size: .75rem; }.player-select option { color: #191919; background: #fff; }.player-select.quality { width: 7rem; }.player-select.audio-quality { width: 9rem; }.quality-pending { position: absolute; right: 1rem; bottom: 5rem; font-size: .7rem; color: #ddd; }
.sidebar-dismiss { position: absolute; z-index: 5; inset: 0; width: 100%; border: 0; border-radius: 0; background: #0002; }.sidebar-dismiss:hover { background: #0002; }.plugin-panel { position: absolute; z-index: 6; top: 0; bottom: 0; right: 0; width: min(22rem, 90vw); overflow: auto; padding: 1.5rem; background: var(--surface); color: var(--ink); }.plugin-panel header { display: flex; align-items: center; justify-content: space-between; margin-bottom: 1.5rem; }.plugin-panel header h2 { font-size: .95rem; }.plugin-panel header button { margin-right: -.5rem; }@media (max-width: 600px) { .overlay-controls { padding: 2rem .75rem max(.5rem, env(safe-area-inset-bottom)); }.control-row { gap: .15rem; }.player-button { min-width: 2.25rem; min-height: 2.75rem; padding: .4rem; }.time { width: 5.5rem; font-size: .65rem; }.volume input { display: none; }.quality { font-size: .65rem; }.speed { display: none; }.player-select.quality { width: 4.4rem; }.player-select.audio-quality { width: 4.8rem; }.player-select { max-width: 5.8rem; font-size: .65rem; }.quality-pending { position: absolute; bottom: 4.5rem; right: 1rem; }.plugin-panel { padding: 1.25rem; }.overlay-top > span { font-size: .75rem; } }
@media (max-width: 380px) { .time { width: 2.5rem; }.time .total-time { display: none; }.player-select { max-width: 4.6rem; }.control-row { gap: .1rem; }.player-button { min-width: 2rem; } }
</style>

<style scoped>.buffering { display: flex; align-items: center; gap: .75rem; font-size: .8rem; }</style>
