<script setup lang="ts">
import PageFrame from '@/components/app-shell/PageFrame.vue'
import { onDeactivated, toRef, watch } from 'vue'
import { onBeforeRouteLeave, useRouter } from 'vue-router'
import VideoDetailView from '@/pages/video-detail/components/VideoDetailView.vue'
import { useVideoDetailPage } from '@/pages/video-detail/hooks/useVideoDetailPage'
import { useServices } from '@/services/context'
import { navigateBack } from '@/app/navigation/back'

defineOptions({ name: 'VideoDetailPage' })
const props = defineProps<{ videoId: string }>()
const router = useRouter()
const videoId = toRef(props, 'videoId')
const { vm, actions } = useVideoDetailPage(useServices(), videoId, (path) => { void router.push(path) })
watch(videoId, () => { void actions.load() }, { immediate: true })
onDeactivated(actions.deactivate)
onBeforeRouteLeave(actions.deactivate)
</script>

<template><PageFrame :ready="vm.status !== 'loading'"><VideoDetailView :status="vm.status" :detail="vm.detail" :favorite-dialog-open="vm.favoriteDialogOpen" :favorite-folders="vm.favoriteFolders" :selected-favorite-node-id="vm.selectedFavoriteNodeId" :already-favorite="vm.alreadyFavorite" @back="navigateBack(router)" @retry="actions.load" @play="actions.play" @open-favorite="actions.openFavorite" @close-favorite="actions.closeFavorite" @select-favorite-folder="actions.selectFavoriteFolder" @add-favorite="actions.addFavorite" /></PageFrame></template>
