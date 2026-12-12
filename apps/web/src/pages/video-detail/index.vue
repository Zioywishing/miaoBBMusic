<script setup lang="ts">
import PageFrame from '@/components/app-shell/PageFrame.vue'
import { onActivated, onDeactivated, toRef, watch } from 'vue'
import { onBeforeRouteLeave, useRoute, useRouter } from 'vue-router'
import MediaPlayer from '@/components/media/MediaPlayer.vue'
import { usePlayerStore } from '@/stores/player'
import VideoDetailView from '@/pages/video-detail/components/VideoDetailView.vue'
import { useVideoDetailPage } from '@/pages/video-detail/hooks/useVideoDetailPage'
import { useServices } from '@/services/context'
import { navigateBack } from '@/app/navigation/back'

defineOptions({ name: 'VideoDetailPage' })
const props = defineProps<{ videoId: string }>()
const router = useRouter(), route = useRoute(), player = usePlayerStore()
const videoId = toRef(props, 'videoId')
const { vm, actions } = useVideoDetailPage(useServices(), videoId, (path) => { void router.push(path) })
watch(videoId, () => { void actions.load() }, { immediate: true })
onDeactivated(actions.deactivate)
onBeforeRouteLeave(actions.deactivate)
function autoplay() {
  if (route.meta.mediaEntry && route.params.videoId === props.videoId) void actions.autoplay()
}
watch(() => [vm.value.status, route.params.videoId], autoplay, { immediate: true })
onActivated(autoplay)
</script>

<template><PageFrame :ready="vm.status !== 'loading'"><VideoDetailView :status="vm.status" :preview="vm.preview" :play-pending="vm.playPending" :play-error="vm.playError" :favorite-pending="vm.favoritePending" :message="vm.message" :expanded="player.expanded" :detail="vm.detail" :favorite-dialog-open="vm.favoriteDialogOpen" :favorite-folders="vm.favoriteFolders" :selected-favorite-node-id="vm.selectedFavoriteNodeId" :already-favorite="vm.alreadyFavorite" @back="navigateBack(router)" @retry="actions.load" @retry-play="actions.retryAutoplay" @play="actions.play" @open-favorite="actions.openFavorite" @close-favorite="actions.closeFavorite" @select-favorite-folder="actions.selectFavoriteFolder" @add-favorite="actions.addFavorite"><template v-if="vm.playbackStarted && player.session?.videoId === props.videoId" #player><MediaPlayer :video-id="props.videoId" :poster-url="vm.detail?.coverUrl ?? vm.preview?.coverUrl" @close="navigateBack(router)" /></template></VideoDetailView></PageFrame></template>
