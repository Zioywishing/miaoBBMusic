<script setup lang="ts">
import PageFrame from '@/components/app-shell/PageFrame.vue'
import PlayerPluginList from '@/components/PlayerPluginList.vue'
import { useRouter } from 'vue-router'
import PlayerView from '@/pages/player/components/PlayerView.vue'
import { useNativePlayerPage } from '@/pages/player/hooks/useNativePlayerPage'
import { useServices } from '@/services/context'
import { navigateBack } from '@/app/navigation/back'
const router = useRouter()
const { vm, actions } = useNativePlayerPage(useServices())
</script>
<template><PageFrame immersive>
  <PlayerView v-if="vm.session" :session="vm.session" :epoch="vm.epoch" :output-generation="vm.outputGeneration" :video-width="vm.videoWidth" :video-height="vm.videoHeight" :video-qualities="vm.videoQualities" :audio-qualities="vm.audioQualities" :audio-quality="vm.audioQuality" :quality-pending="vm.qualityPending" :playback-buffering="vm.playbackBuffering" :wait-reason="vm.waitReason" :playback-error="vm.playbackError" :playback-failed="vm.playbackFailed" :desired-playing="vm.desiredPlaying" :volume="vm.volume" :volume-label="vm.volumeLabel" :playback-rate-label="vm.playbackRateLabel" @back="navigateBack(router, `/video/${encodeURIComponent(vm.session.videoId)}`)" @retry="actions.retryPlayback" @toggle="actions.togglePlayback" @seek="actions.seek" @volume="actions.setVolume" @playback-rate="actions.cyclePlaybackRate" @quality="actions.changeQuality" @audio-quality="actions.changeAudioQuality" @fullscreen="actions.fullscreen" @error="actions.report"><template #plugins><PlayerPluginList :nodes="vm.nodes" :edges="vm.edges" :revision="vm.graphRevision" :apply-nodes="actions.setNodes" :apply-graph="actions.setGraph" /></template></PlayerView>
  <section v-else class="empty"><h1>还没有正在播放的视频</h1><button @click="router.push('/search')">去搜索</button></section>
</PageFrame></template>
<style scoped>.empty { color: var(--ink); background: var(--surface); min-height: 100dvh; display: grid; justify-items: center; align-content: center; gap: 1.5rem; } .empty h1 { font-size: 1rem; }</style>
