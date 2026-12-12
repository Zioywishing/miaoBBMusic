<script setup lang="ts">
import { computed, nextTick, onBeforeUnmount, onMounted, ref, watch } from 'vue'
import { ArrowLeft, Maximize2, Minimize2, Pause, Play, Volume2, VolumeX, MoreHorizontal, X, Check } from '@lucide/vue'
import WebVideoSurface from '@/components/media/WebVideoSurface.vue'
import { registerBackHandler } from '@/app/navigation/back'
interface PlayerSessionView { videoId?: string; sessionId: string; title: string; positionMs: number; durationMs: number; positionLabel: string; durationLabel: string; quality: number; qualityLabel: string }
const props = withDefaults(defineProps<{ session: PlayerSessionView; epoch: number; outputGeneration?: number; videoWidth?: number; videoHeight?: number; videoQualities?: { value: number; label: string }[]; audioQualities?: { value: number; label: string }[]; audioQuality?: number; qualityPending?: boolean; playbackBuffering: boolean; waitReason?: string; playbackError?: string; playbackFailed?: boolean; covered?: boolean; pluginDetail?: boolean; fullscreen?: boolean; posterUrl?: string; embedded?: boolean; desiredPlaying?: boolean; volume: number; volumeLabel: string; playbackRateLabel: string }>(), { desiredPlaying: false })
const emit = defineEmits<{ back: []; retry: []; toggle: []; quality: [value: number]; audioQuality: [value: number]; seek: [value: number]; volume: [value: number]; playbackRate: []; rate: [value: number]; fullscreen: []; closePlugin: []; error: [error: unknown] }>()
type Panel = 'plugins' | 'quality' | 'audio' | 'speed'
const root = ref<HTMLElement>(), panel = ref<HTMLElement>(), pluginButton = ref<HTMLButtonElement>(), pluginList = ref<HTMLElement>()
const sidebar = ref<Panel | null>(props.pluginDetail ? 'plugins' : null), visible = ref(true), loadingVisible = ref(false)
let trigger: HTMLElement | undefined, sidebarFocus: HTMLElement | undefined
let pluginScroll = 0
let hideTimer: ReturnType<typeof setTimeout> | undefined
const playing = computed(() => props.desiredPlaying)
const showControls = computed(() => visible.value || !playing.value || props.playbackBuffering || !!props.playbackError || !!sidebar.value)
const seekDraft = ref<number>(), seekPhase = ref<'idle' | 'dragging' | 'pending'>('idle')
const position = computed(() => seekDraft.value ?? props.session.positionMs)
const positionLabel = computed(() => seekDraft.value === undefined ? props.session.positionLabel : `${Math.floor(position.value / 60000)}:${String(Math.floor(position.value / 1000) % 60).padStart(2, '0')}`)
const progress = computed(() => props.session.durationMs > 0 ? Math.max(0, Math.min(100, position.value / props.session.durationMs * 100)) : 0)
const title = computed(() => ({ plugins: '插件', quality: '画质', audio: '音质', speed: '播放速度' })[sidebar.value ?? 'plugins'])
function previewSeek(event: Event) {
  seekPhase.value = 'dragging'; seekDraft.value = Number((event.currentTarget as HTMLInputElement).value)
}
function commitSeek(event: Event) {
  const target = seekDraft.value ?? Number((event.currentTarget as HTMLInputElement).value)
  seekDraft.value = target; seekPhase.value = 'pending'; emit('seek', target)
}
function cancelSeek() { seekDraft.value = undefined; seekPhase.value = 'idle' }
watch(() => [props.epoch, props.session.positionMs], () => {
  if (seekPhase.value === 'pending' && seekDraft.value !== undefined && Math.abs(props.session.positionMs - seekDraft.value) <= 1000) cancelSeek()
})
watch(() => props.playbackError, error => { if (error) cancelSeek() })
function reveal() {
  visible.value = true; clearTimeout(hideTimer)
  if (playing.value && !sidebar.value) hideTimer = setTimeout(() => { if (!root.value?.querySelector('.overlay-controls:focus-within')) visible.value = false }, 2400)
}
function focusSidebar() {
  const target = sidebarFocus && panel.value?.contains(sidebarFocus) ? sidebarFocus : panel.value?.querySelector<HTMLElement>('button')
  target?.focus({ preventScroll: true }); sidebarFocus = undefined
}
async function openSidebar(kind: Panel = 'plugins', event?: Event) {
  if (event?.currentTarget instanceof HTMLElement) trigger = event.currentTarget
  sidebar.value = kind; reveal(); await nextTick()
  if (sidebar.value && !props.covered) focusSidebar()
}
function closeSidebar() {
  sidebar.value = null; sidebarFocus = undefined
  if (props.pluginDetail) emit('closePlugin')
  reveal(); (trigger?.isConnected ? trigger : pluginButton.value)?.focus({ preventScroll: true })
}
function documentKeydown(event: KeyboardEvent) {
  if (event.key === 'Escape' && !event.defaultPrevented && sidebar.value && !props.covered && !props.pluginDetail && !document.querySelector('dialog[open]')) { event.preventDefault(); closeSidebar() }
}
function keydown(event: KeyboardEvent) {
  if (props.covered || event.defaultPrevented) return
  if (sidebar.value) {
    if (event.key === 'Escape' && !props.pluginDetail) { event.preventDefault(); closeSidebar(); return }
    if (event.key === 'Tab') {
      const items = [...(panel.value?.querySelectorAll<HTMLElement>('button:not(:disabled), input:not(:disabled), a[href], iframe') ?? [])].filter(item => item.tabIndex >= 0 && !item.closest('[inert], [hidden]') && item.getClientRects().length)
      const first = items[0], last = items.at(-1)
      if (event.shiftKey && document.activeElement === first) { event.preventDefault(); last?.focus() }
      else if (!event.shiftKey && document.activeElement === last) { event.preventDefault(); first?.focus() }
    }
    return
  }
  if ((event.target as HTMLElement).closest('input, select, button, a')) return
  if ([' ', 'k', 'ArrowLeft', 'ArrowRight', 'f'].includes(event.key)) {
    event.preventDefault(); reveal()
    if (event.key === ' ' || event.key === 'k') emit('toggle')
    if (event.key === 'ArrowLeft') emit('seek', Math.max(0, props.session.positionMs - 10000))
    if (event.key === 'ArrowRight') emit('seek', Math.min(props.session.durationMs, props.session.positionMs + 10000))
    if (event.key === 'f') emit('fullscreen')
  }
}
watch(playing, reveal)
watch(() => props.playbackBuffering, buffering => {
  loadingVisible.value = buffering
}, { immediate: true })
watch(() => props.covered, async covered => {
  if (covered) { const active = document.activeElement; sidebarFocus = active instanceof HTMLElement && panel.value?.contains(active) ? active : undefined }
  else if (sidebar.value) { await nextTick(); if (sidebar.value && !props.covered) focusSidebar() }
})
watch(() => props.pluginDetail, async detail => {
  if (detail) {
    const active = document.activeElement
    sidebarFocus = active instanceof HTMLElement && pluginList.value?.contains(active) ? active : undefined
    pluginScroll = panel.value?.scrollTop ?? 0
    sidebar.value = 'plugins'
    await nextTick(); if (panel.value) panel.value.scrollTop = 0
  } else if (sidebar.value === 'plugins') { await nextTick(); if (panel.value) panel.value.scrollTop = pluginScroll; focusSidebar() }
})
watch(() => props.session.sessionId, () => { cancelSeek(); closeSidebar(); reveal() })
onMounted(() => { document.addEventListener('keydown', documentKeydown); root.value?.focus({ preventScroll: true }); reveal() })
const removeBack = registerBackHandler(() => { if (props.covered || props.pluginDetail || !sidebar.value) return false; closeSidebar(); return true })
onBeforeUnmount(() => { document.removeEventListener('keydown', documentKeydown); clearTimeout(hideTimer); removeBack() })
</script>
<template>
  <section ref="root" class="player-page" :data-media-key="session.videoId" data-media-kind="player" :inert="covered" :class="{ 'controls-hidden': !showControls, embedded }" tabindex="0" aria-label="视频播放器" @pointermove="reveal" @pointerdown="reveal" @keydown="keydown" @focusin="reveal">
    <WebVideoSurface :poster-url="posterUrl" :fullscreen="fullscreen" :epoch="epoch" :output-generation="outputGeneration" :width="videoWidth" :height="videoHeight" @click="emit('toggle')" @dblclick="emit('fullscreen')" @error="emit('error', $event)" />
    <div class="overlay-top" :inert="!showControls || !!sidebar"><button class="player-button" aria-label="返回" @click="emit('back')"><ArrowLeft /></button><span>{{ session.title }}</span></div>
    <Transition name="fade"><div v-if="loadingVisible" class="buffering" role="status" aria-label="正在加载"><span class="player-spinner" aria-hidden="true"></span></div></Transition>
    <button v-if="!playbackBuffering && !playing && !playbackFailed && !sidebar" class="center-play" aria-label="播放" @click="emit('toggle')"><Play fill="currentColor" /></button>
    <div v-if="playbackError" class="playback-error" role="alert"><span>{{ playbackError }}</span><button v-if="playbackFailed" class="player-button" @click="emit('retry')">重试</button></div>
    <div class="overlay-controls" :inert="!showControls || !!sidebar" @pointerdown.stop>
      <div class="timeline" :style="{ '--played': `${progress}%` }"><div class="timeline-track" aria-hidden="true"><div class="timeline-fill"></div></div><input type="range" min="0" :max="session.durationMs" :value="position" step="1000" aria-label="播放进度" :aria-valuetext="`${positionLabel} / ${session.durationLabel}`" @pointerdown="previewSeek" @input="previewSeek" @change="commitSeek" @pointercancel="cancelSeek" /></div>
      <div class="control-row">
        <button class="player-button" :aria-label="playing ? '暂停' : '播放'" @click="emit('toggle')"><Pause v-if="playing" /><Play v-else /></button>
        <span class="time">{{ positionLabel }}<span class="total-time"> / {{ session.durationLabel }}</span></span><div class="spacer"></div>
        <div class="volume"><button class="player-button" :aria-label="volume > 0 ? '静音' : '取消静音'" @click="emit('volume', volume > 0 ? 0 : 1)"><Volume2 v-if="volume > 0" /><VolumeX v-else /></button><input type="range" min="0" max="1" step="0.05" :value="volume" aria-label="音量" @input="emit('volume', Number(($event.target as HTMLInputElement).value))" /></div>
        <button class="player-button quality" aria-label="分辨率" :disabled="qualityPending || !videoQualities?.length" @click="openSidebar('quality', $event)">{{ session.qualityLabel }}</button>
        <button class="player-button audio-quality" aria-label="音轨质量" :disabled="qualityPending || !audioQualities?.length" @click="openSidebar('audio', $event)">{{ audioQualities?.find(item => item.value === audioQuality)?.label.split(' · ')[0] ?? '音质' }}</button>
        <button class="player-button speed" aria-label="播放速度" @click="openSidebar('speed', $event)">{{ playbackRateLabel }}</button>
        <button ref="pluginButton" class="player-button" aria-label="插件列表" :aria-expanded="sidebar === 'plugins'" @click="openSidebar('plugins', $event)"><MoreHorizontal /></button>
        <button class="player-button" :aria-label="fullscreen ? '退出全屏' : '全屏'" @click="emit('fullscreen')"><Minimize2 v-if="fullscreen" /><Maximize2 v-else /></button>
      </div>
      <span v-if="qualityPending" class="quality-pending" role="status" aria-label="正在切换画质"><span class="player-spinner" aria-hidden="true"></span></span>
    </div>
    <Transition name="fade"><button v-if="sidebar" class="sidebar-dismiss" tabindex="-1" aria-label="关闭播放器设置" @click="closeSidebar"></button></Transition>
    <Transition name="panel"><aside v-if="sidebar" ref="panel" class="plugin-panel" role="dialog" aria-modal="true" :aria-label="sidebar === 'plugins' ? '播放器插件' : title">
      <header v-if="!pluginDetail || sidebar !== 'plugins'"><h2>{{ title }}</h2><button class="player-button" aria-label="关闭插件" @click="closeSidebar"><X /></button></header>
      <button v-else class="player-button detail-close" aria-label="关闭插件" @click="closeSidebar"><X /></button>
      <div v-if="sidebar === 'plugins'" class="plugin-content" :class="{ 'is-detail': pluginDetail }">
        <Transition name="content-motion"><div v-show="!pluginDetail" ref="pluginList" :inert="pluginDetail" :aria-hidden="pluginDetail"><slot name="plugins" /></div></Transition>
        <Transition name="content-motion"><div v-if="pluginDetail" class="plugin-detail"><slot name="plugin-detail" /></div></Transition>
      </div>
      <div v-else class="player-options" role="listbox" :aria-label="title">
        <button v-for="item in sidebar === 'quality' ? videoQualities : sidebar === 'audio' ? audioQualities : [1, 1.25, 1.5, 2].map(value => ({ value, label: `${value}×` }))" :key="item.value" class="player-option" role="option" :aria-selected="sidebar === 'quality' ? item.value === session.quality : sidebar === 'audio' ? item.value === audioQuality : item.label === playbackRateLabel" @click="sidebar === 'quality' ? emit('quality', item.value) : sidebar === 'audio' ? emit('audioQuality', item.value) : emit('rate', item.value)"><span>{{ item.label }}</span><Check v-if="sidebar === 'quality' ? item.value === session.quality : sidebar === 'audio' ? item.value === audioQuality : item.label === playbackRateLabel" /></button>
      </div>
    </aside></Transition>
  </section>
</template>
<style scoped>
.player-page{position:fixed;inset:0;width:100%;height:100dvh;container:player / inline-size;overflow:clip;outline:none;color:#fff;background:#000}
.player-page.embedded{position:absolute;height:100%}
.overlay-top{position:absolute;z-index:2;top:0;left:0;right:0;display:flex;align-items:center;gap:1rem;padding:max(.75rem,env(safe-area-inset-top)) max(1rem,env(safe-area-inset-right)) 3rem max(1rem,env(safe-area-inset-left));background:linear-gradient(to bottom,#000c,transparent)}.overlay-top>span{max-width:75%;overflow:hidden;text-overflow:ellipsis;white-space:nowrap;font-size:.8rem;opacity:.85}
.player-button{display:inline-flex;align-items:center;justify-content:center;min-width:2.5rem;min-height:2.75rem;padding:.5rem;border:0;border-radius:.25rem;color:inherit;background:transparent;font:inherit;font-size:.75rem;cursor:pointer;transition:background var(--motion-duration) var(--motion-easing)}.player-button:hover{background:#ffffff18}.player-button:disabled{opacity:.45;cursor:default}.player-button svg{width:1.25rem;height:1.25rem}.player-button:focus-visible,.player-option:focus-visible{outline:2px solid #fffa;outline-offset:2px}
.overlay-controls{pointer-events:none;position:absolute;z-index:2;bottom:0;left:0;right:0;padding:4.5rem max(1.5rem,env(safe-area-inset-right)) max(.75rem,env(safe-area-inset-bottom)) max(1.5rem,env(safe-area-inset-left));background:linear-gradient(to bottom,transparent,#000d)}
.overlay-controls>.timeline,.overlay-controls>.control-row,.overlay-controls>.quality-pending{pointer-events:auto}.controls-hidden .overlay-controls>.timeline,.controls-hidden .overlay-controls>.control-row,.controls-hidden .overlay-controls>.quality-pending{pointer-events:none}
.timeline{position:relative;height:1.5rem;width:100%;margin-bottom:.15rem}.timeline-track{position:absolute;inset:calc(50% - .1rem) 0 auto;height:.2rem;border-radius:1rem;overflow:hidden;background:#ffffff38}.timeline-fill{width:100%;height:100%;background:linear-gradient(to right,#24cfd0 0%,#34d481 100%);clip-path:inset(0 calc(100% - var(--played)) 0 0)}.timeline input{-webkit-appearance:none;appearance:none;position:absolute;inset:0;width:100%;height:100%;margin:0;cursor:pointer;background:transparent}.timeline input::-webkit-slider-runnable-track{height:.2rem;background:transparent}.timeline input::-webkit-slider-thumb{-webkit-appearance:none;width:.75rem;height:.75rem;margin-top:-.275rem;border:0;border-radius:50%;background:#fff;opacity:0;transition:opacity var(--motion-duration) var(--motion-easing)}.timeline:hover input::-webkit-slider-thumb,.timeline input:focus-visible::-webkit-slider-thumb{opacity:1}.timeline input::-moz-range-track{height:.2rem;background:transparent}.timeline input::-moz-range-thumb{width:.75rem;height:.75rem;border:0;border-radius:50%;background:#fff}
.control-row{display:flex;align-items:center;gap:.5rem}.time{display:inline-block;width:7rem;font-size:.75rem;white-space:nowrap;font-variant-numeric:tabular-nums;color:#eee}.spacer{flex:1}.volume{display:flex;align-items:center}.volume input{width:4.5rem;accent-color:#fff}.center-play{position:absolute;z-index:2;inset:50% auto auto 50%;transform:translate(-50%,-50%);width:4rem;height:4rem;padding:0;display:grid;place-items:center;color:#fff;background:#0005;border:0;border-radius:50%}.center-play svg{width:1.8rem;height:1.8rem}
.buffering{position:absolute;z-index:3;inset:0;display:grid;place-items:center;pointer-events:none}.player-spinner{display:inline-block;width:2rem;height:2rem;border:2px solid #ffffff50;border-top-color:#fff;border-radius:50%;animation:player-spin var(--motion-loading-duration,.9s) linear infinite}.quality-pending{position:absolute;right:1rem;bottom:5rem}.quality-pending .player-spinner{width:1rem;height:1rem}.playback-error{position:absolute;z-index:4;top:5rem;left:50%;transform:translateX(-50%);display:flex;align-items:center;gap:1rem;width:max-content;max-width:85%;padding:.5rem 1rem;background:#191919eb;color:#eee;border-radius:.25rem;font-size:.8rem}
.overlay-top,.overlay-controls{transition:opacity var(--motion-duration) var(--motion-easing),translate var(--motion-duration) var(--motion-easing)}.controls-hidden .overlay-top{translate:0 -.5rem}.controls-hidden .overlay-controls{translate:0 .5rem}.controls-hidden{cursor:none}.controls-hidden .overlay-top,.controls-hidden .overlay-controls{opacity:0;pointer-events:none}
.sidebar-dismiss{position:absolute;z-index:5;inset:0;width:100%;border:0;border-radius:0;background:#0002;cursor:default}.sidebar-dismiss:hover{background:#0002}.plugin-panel{--ink:#f5f5f5;--muted:#b4b4b4;--line:#ffffff20;--surface:#191919;--soft:#ffffff12;--focus:#ddd;position:absolute;z-index:6;top:0;bottom:0;right:0;width:min(22rem,90%);overflow:auto;overscroll-behavior:contain;scrollbar-gutter:stable;padding:max(1.5rem,env(safe-area-inset-top)) 1.5rem max(1.5rem,env(safe-area-inset-bottom));background:#000c;color:var(--ink);color-scheme:dark}.plugin-panel>header{display:flex;align-items:center;justify-content:space-between;margin-bottom:1.5rem}.plugin-panel h2{font-size:.95rem}.plugin-panel>header button{margin-right:-.5rem}.detail-close{position:absolute;z-index:2;right:1rem;top:max(1.25rem,env(safe-area-inset-top))}.plugin-detail{min-width:0}.player-option{display:flex;align-items:center;justify-content:space-between;width:100%;min-height:3.5rem;padding:.75rem 0;border:0;border-bottom:1px solid var(--line);background:transparent;color:inherit;text-align:left;font:inherit;font-size:.85rem;cursor:pointer}.player-option:hover{background:var(--soft)}.player-option svg{width:1rem;height:1rem}
@keyframes player-spin{to{transform:rotate(360deg)}}
.plugin-content{display:grid;min-width:0}.plugin-content>div{grid-area:1/1;min-width:0;align-self:start}.plugin-content:not(.is-detail) .content-motion-enter-from{transform:translateX(-.5rem)}.plugin-content:not(.is-detail) .content-motion-leave-to{transform:translateX(.75rem)}
@media(prefers-reduced-motion:reduce){.player-spinner{animation:none}}
@media(pointer:coarse){.timeline input::-webkit-slider-thumb{opacity:1}}
@container player (max-width:600px){.overlay-controls{padding:4rem .75rem max(.5rem,env(safe-area-inset-bottom))}.control-row{gap:.1rem}.player-button{min-width:2.25rem;padding:.4rem}.time{width:5.5rem;font-size:.65rem}.volume input{display:none}.quality,.audio-quality{font-size:.65rem}.plugin-panel{padding:1.25rem}.overlay-top>span{font-size:.75rem}}
@container player (max-width:380px){.time{width:2.5rem}.total-time{display:none}.speed{display:none}.player-button{min-width:2rem}.audio-quality{max-width:3.5rem;overflow:hidden;white-space:nowrap}}
</style>
