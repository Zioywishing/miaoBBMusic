<script setup lang="ts">
import { useRouter } from 'vue-router'
import PlayerView from '@/pages/player/components/PlayerView.vue'
import { useSegmentedPlayerPage } from '@/pages/player/hooks/useSegmentedPlayerPage'
import { useServices } from '@/services/context'

const router = useRouter()
const { vm, actions } = useSegmentedPlayerPage(useServices())
</script>

<template>
  <PlayerView v-if="vm.session" :session="vm.session" :separation-status="vm.separationStatus" :instrumental-pending="vm.instrumentalPending" :separation-title="vm.separationTitle" :separation-description="vm.separationDescription" :separation-progress-style="vm.separationProgressStyle" :playback-buffering="vm.playbackBuffering" :playback-error="vm.playbackError" :playback-failed="vm.playbackFailed" :desired-playing="vm.desiredPlaying" :volume="vm.volume" :volume-label="vm.volumeLabel" :playback-rate-label="vm.playbackRateLabel" @back="router.back" @retry="actions.retryPlayback" @toggle="actions.togglePlayback" @seek="actions.seek" @volume="actions.setVolume" @playback-rate="actions.cyclePlaybackRate" @quality="actions.changeQuality" @original="actions.setAudioMode('original')" @instrumental="actions.enableInstrumental" @cancel-separation="actions.cancelCurrentSeparation" @media-time="actions.captureMediaTime" @media-ended="actions.mediaEnded" @media-ready="actions.syncMedia" @fullscreen="actions.fullscreen" />
  <section v-else class="empty"><h1>还没有正在播放的视频</h1><button @click="router.push('/search')">去搜索</button></section>
</template>

<style scoped>
.empty { min-height: 60vh; display: grid; place-items: center; align-content: center; gap: 18px; }.empty button { min-height: 44px; padding: 0 20px; color: #fff; background: var(--blue); border: 0; border-radius: 12px; }
@media (max-width: 750px) { .empty { min-height: 80rem; gap: 3.2rem; }.empty h1 { font-size: 5.3333rem; }.empty button { min-height: 10.6667rem; padding: 0 4.2667rem; border-radius: 2.4rem; font-size: 3.4667rem; } }
</style>
