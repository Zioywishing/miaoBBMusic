<script setup lang="ts">
import PageFrame from '@/components/app-shell/PageFrame.vue'
import PlayerPluginList from '@/components/PlayerPluginList.vue'
import { useRouter, useRoute, RouterView } from 'vue-router'
import PlayerView from '@/pages/player/components/PlayerView.vue'
import { useWebPlayerPage } from '@/pages/player/hooks/useWebPlayerPage'
import { useServices } from '@/services/context'
import { navigateBack } from '@/app/navigation/back'
const router = useRouter(), route = useRoute()
const { vm, actions } = useWebPlayerPage(useServices())
</script>
<template><PageFrame immersive>
  <PlayerView :covered="!!route.params.pluginId" v-if="vm.session" :session="vm.session" :epoch="vm.epoch" :output-generation="vm.outputGeneration" :video-width="vm.videoWidth" :video-height="vm.videoHeight" :video-qualities="vm.videoQualities" :audio-qualities="vm.audioQualities" :audio-quality="vm.audioQuality" :quality-pending="vm.qualityPending" :playback-buffering="vm.playbackBuffering" :wait-reason="vm.waitReason" :playback-error="vm.playbackError" :playback-failed="vm.playbackFailed" :desired-playing="vm.desiredPlaying" :volume="vm.volume" :volume-label="vm.volumeLabel" :playback-rate-label="vm.playbackRateLabel" @back="navigateBack(router, `/video/${encodeURIComponent(vm.session.videoId)}`)" @retry="actions.retryPlayback" @toggle="actions.togglePlayback" @seek="actions.seek" @volume="actions.setVolume" @playback-rate="actions.cyclePlaybackRate" @quality="actions.changeQuality" @audio-quality="actions.changeAudioQuality" @fullscreen="actions.fullscreen" @error="actions.report"><template #plugins><PlayerPluginList :nodes="vm.nodes" :apply-nodes="actions.setNodes" /></template></PlayerView>
  <section v-else class="empty"><h1>还没有正在播放的视频</h1><button @click="router.push('/search')">去搜索</button></section>
<RouterView v-slot="{Component}"><div v-if="Component" class="plugin-route"><component :is="Component" :key="String(route.params.pluginId)"/></div></RouterView></PageFrame></template>
<style scoped>.plugin-route{position:fixed;inset:0;z-index:20;background:var(--surface);color:var(--ink)}.empty { color: var(--ink); background: var(--surface); min-height: 100dvh; display: grid; justify-items: center; align-content: center; gap: 1.5rem; } .empty h1 { font-size: 1rem; }</style>
