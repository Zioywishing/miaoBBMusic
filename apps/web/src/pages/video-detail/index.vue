<script setup lang="ts">
import { computed, watch } from 'vue'
import { useRoute, useRouter } from 'vue-router'
import VideoDetailView from '@/pages/video-detail/components/VideoDetailView.vue'
import { useVideoDetailPage } from '@/pages/video-detail/hooks/useVideoDetailPage'
import { useServices } from '@/services/context'

const route = useRoute()
const router = useRouter()
const videoId = computed(() => typeof route.params.videoId === 'string' ? route.params.videoId : '')
const { vm, actions } = useVideoDetailPage(useServices(), videoId, (path) => { void router.push(path) })
watch(videoId, () => { void actions.load() }, { immediate: true })
</script>

<template><VideoDetailView :status="vm.status" :detail="vm.detail" :favorite-dialog-open="vm.favoriteDialogOpen" :favorite-folders="vm.favoriteFolders" :selected-favorite-node-id="vm.selectedFavoriteNodeId" :already-favorite="vm.alreadyFavorite" @back="actions.back" @retry="actions.load" @play="actions.play" @open-favorite="actions.openFavorite" @close-favorite="actions.closeFavorite" @select-favorite-folder="actions.selectFavoriteFolder" @add-favorite="actions.addFavorite" /></template>
